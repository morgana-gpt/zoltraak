//! Direct native-word input and affine preparation.
use super::*;
pub(super) fn scatter(s: &Shape, source: &[u64]) -> Vec<Part> {
    let maps = s.key.maps.get_or_init(|| PreparedMaps::new(s.key));
    let mut width = vec![0; s.program.components.len()];
    let mut tiles = vec![vec![]; width.len()];
    for tile in &s.header.tiles {
        let component = tile.component as usize;
        width[component] = width[component].max(tile.local.offset as usize + (1 << tile.local.free_bits));
        tiles[component].push(tile);
    }
    let mut parts: Vec<_> = s.program.components.iter().enumerate().map(|(component, spec)| {
        let n = s.statement.counts[component] as usize;
        let columns = if n == 0 { 0 } else { width[component] };
        let boolean_end = spec.bit_end(s.x()) as usize;
        let bit_columns = columns.min(boolean_end);
        let words = bit_columns.div_ceil(64) + columns.saturating_sub(boolean_end);
        Part { n, input: vec![],
            word_input: Some(WordInput { boolean_end, bit_columns, source_columns: columns,
                words: vec![vec![]; words] }),
            channels: std::array::from_fn(|channel| {
                if n == 0 || channel >= 3 { return vec![]; }
                maps.component(s.key, component).channels[channel].iter()
                    .map(|_| Values::zero(false, 0)).collect()
            }), component_packs: Some(vec![]) }
    }).collect();
    {
        let _span = tracing::info_span!("Word-native input columns").entered();
        let mut jobs = Vec::new();
        for (component, part) in parts.iter_mut().enumerate() {
            let input = part.word_input.as_mut().unwrap();
            let boolean_words = input.bit_columns.div_ceil(64);
            for (column, words) in input.words.iter_mut().enumerate() {
                let bit = column < boolean_words;
                let local = if bit { column * 64 } else { input.boolean_end + column - boolean_words };
                jobs.push((component, part.n, local, bit, words));
            }
        }
        parallel::chunks_mut(&mut jobs, 1, |_, job| {
            let (component, count, local, bit, words) = &mut job[0];
            words.resize(*count, 0);
            let mut seen = 0u64;
            for tile in &tiles[*component] {
                let start = tile.local.offset as usize;
                if *local < start || *local - start >= 1 << tile.local.free_bits { continue; }
                let b = usize::from(tile.instance_bits);
                let n = 1usize << b;
                let y = offset(*count as u64, b) as usize;
                let column = (*local - start) >> (6 * usize::from(*bit));
                let first = (tile.source_offset as usize >> 6) + column * n;
                let source = source.get(first..).unwrap_or_default();
                let live = source.len().min(n);
                let destination = &mut words[y..y + live];
                if seen & (1u64 << b) == 0 { destination.copy_from_slice(&source[..live]); }
                else { for (a, &b) in destination.iter_mut().zip(source) { *a ^= b; } }
                seen |= 1u64 << b;
            }
        });
    }
    {
        let _span = tracing::info_span!("Word-native field affine maps").entered();
        let jobs: Vec<_> = parts.iter().enumerate().filter(|(_, p)| p.n != 0)
            .flat_map(|(component, _)| maps.component(s.key, component).channels[..3]
                .iter().enumerate().flat_map(move |(channel, rows)| rows.iter().enumerate()
                    .map(move |(row, map)| (component, channel, row, map)))).collect();
        let values = parallel::map_collect(jobs.len(), |i| {
            let (component, _, _, map) = jobs[i];
            map.apply(&parts[component], 0, parts[component].n)
        });
        for ((component, channel, row, _), value) in jobs.into_iter().zip(values) {
            parts[component].channels[channel][row] = value;
        }
    }
    {
        let _span = tracing::info_span!("Word-native packed allocation").entered();
        let descriptors: Vec<_> = parts.iter().enumerate().filter(|(_, p)| p.n != 0)
            .flat_map(|(component, part)| {
                let rows = maps.component(s.key, component).channels[3..6].iter().map(Vec::len).max().unwrap();
                (0..rows.div_ceil(64)).map(move |row| (component, row, part.n))
            }).collect();
        let buffers = parallel::map_collect(descriptors.len(), |i| {
            let (component, row, count) = descriptors[i];
            (component, ComponentPack { row, words: std::array::from_fn(|_| vec![0; count]) })
        });
        for (component, pack) in buffers { parts[component].component_packs.as_mut().unwrap().push(pack); }
    }
    {
        let _span = tracing::info_span!("Word-native Boolean affine maps").entered();
        let mut jobs = Vec::new();
        for (component, part) in parts.iter_mut().enumerate().filter(|(_, p)| p.n != 0) {
            let input = part.word_input.as_ref().unwrap();
            let maps = maps.component(s.key, component);
            for pack in part.component_packs.as_mut().unwrap() {
                let [a, b, c] = &mut pack.words;
                for (block, ((a, b), c)) in a.chunks_mut(4096).zip(b.chunks_mut(4096))
                    .zip(c.chunks_mut(4096)).enumerate()
                { jobs.push((input, maps, pack.row * 64, block * 4096, [a, b, c])); }
            }
        }
        parallel::chunks_mut(&mut jobs, 1, |_, job| {
            let (input, maps, row, first, destination) = &mut job[0];
            maps.word_boolean_pack_columns(*row, *first, destination, |column| input.column(column));
        });
    }
    {
        let _span = tracing::info_span!("Word-native zero pack filter").entered();
        for part in &mut parts {
            part.component_packs.as_mut().unwrap().retain(|pack| pack.words.iter()
                .any(|operand| operand.iter().any(|&word| word != 0)));
        }
    }
    parts
}
