from pathlib import Path
p=Path('src/verifier/prover/axis_bench.rs');s=p.read_text()
s=s.replace('    mu: [F128; 16],','    mu: &[F128],')
s=s.replace('"ordinary" | "ordinary-current" | "x" | "y" | "y-w"','"ordinary" | "ordinary-current" | "x" | "y" | "y-w" | "rmfe16" | "rs64"')
s=s.replace('    let yb = log(n).max(4);','    let yb = log(n).max(if mode=="rs64" { 6 } else { 4 });\n    let canonical_y = point(log(n).max(6),440);')
s=s.replace('matches!(mode, "y" | "y-w" | "ordinary-current")','matches!(mode, "y" | "y-w" | "ordinary-current" | "rmfe16" | "rs64")')
anchor='    } else {\n        let encoded = if let Some(encoded) = prepared_y.take() {'
pos=s.index(anchor)
new='''    } else if mode == "rmfe16" {
        // Production packing and visit-first order; absent rows remain at
        // their original coordinates, just as layer::embedded does.
        let active:Vec<usize>=(0..rows).filter(|&r|abc.iter().any(|op|op[r].iter().any(|&v|v!=0))).collect();
        let encoded:Encoded=parallel::map_collect(active.len(),|i|{
            let r=active[i];let e=std::array::from_fn::<_,3,_>(|j|embed_column(&abc[j][r],n));
            (0..n.div_ceil(16)).map(|g|[e[0][g],e[1][g],e[2][g]]).collect()
        });
        timing.insert("abc_encoding_ms".into(),json!(ms(t)));
        let axes=[eq_table(&beta_y[4..]),vec![O],eq_table(&beta_a),vec![O]];
        let outer:Vec<F128>=active.iter().map(|&r|axes[2][r]).collect();
        let t=Instant::now();let product=products(&encoded,&axes[0],&outer);
        timing.insert("product_projection_ms".into(),json!(ms(t)));
        assert_eq!(projection(&product,&low_weights),Z);
        coeff=Some(eval(&product,xi));
        let mixing=basis::mu_at(xi);terminal_kappa=mixing.iter().sum();mu=Some(mixing.to_vec());
        let t=Instant::now();let evaluate=basis::PolyEval::new(xi,3);
        let table=parallel::map_collect(encoded.len(),|i|Row{index:active[i],values:encoded[i].iter().map(|v|v.map(|p|evaluate.eval(&[u64::from(p)]))).collect()});
        drop(encoded);
        let widths=[yb-4,0,ab,0];
        let cube=Cubic::new(widths,table,vec![Weight{scale:O,axes:axes.clone()}],terminal_kappa);
        timing.insert("field_table_ms".into(),json!(ms(t)));
        (widths,axes,cube)
    } else if mode == "rs64" {
        use super::rs64;
        let operands:Vec<rs64::Operands>=(0..rows).filter_map(|r|{
            let words=std::array::from_fn::<_,3,_>(|j|abc[j][r].as_slice());
            words.iter().any(|v|v.iter().any(|&w|w!=0)).then_some(rs64::Operands{component:0,row:r,words})
        }).collect();
        let (packs,rest)=rs64::pack_weights(&beta_y[6..]);
        let row_weights=eq_table(&beta_a);
        timing.insert("rs64_setup_ms".into(),json!(ms(t)));
        let t=Instant::now();let message=rs64::message(&operands,&rest,|r|row_weights[r.row]);
        timing.insert("rs64_message_ms".into(),json!(ms(t)));
        let t=Instant::now();coeff=Some(native(crate::verifier::rs64::evaluate(&scalars(&message),scalar(xi))));
        let mixing:Vec<F128>=crate::verifier::rs64::weights(scalar(xi)).into_iter().map(native).collect();
        timing.insert("rs64_interpolation_ms".into(),json!(ms(t)));
        let t=Instant::now();let folded=rs64::fold(&operands,&mixing);
        let table=operands.iter().zip(folded).map(|(r,values)|Row{index:r.row,values}).collect();
        let widths=[yb-6,0,ab,0];let axes=[packs,vec![O],row_weights,vec![O]];
        let cube=Cubic::new(widths,table,vec![Weight{scale:O,axes:axes.clone()}],O);
        mu=Some(mixing);timing.insert("rs64_field_fold_ms".into(),json!(ms(t)));
        (widths,axes,cube)
'''
s=s[:pos]+new+s[pos:]
s=s.replace('        mu = Some(m);','        mu = Some(m.to_vec());')
s=s.replace('    let challenges = if mode == "ordinary-current" {','    let challenges = if mode == "rs64" {\n        [random_y[6..].to_vec(),vec![],random_a.clone(),vec![]]\n    } else if mode == "rmfe16" {\n        [random_y[4..].to_vec(),vec![],random_a.clone(),vec![]]\n    } else if mode == "ordinary-current" {')
s=s.replace('        let low = if is_y {','''        let low = if mode == "rs64" {
            let aa=eq_table(&random_a);
            let rows:Vec<(F128,&[u64])>=(0..3).flat_map(|j|{
                let (aa,abc,scales)=(&aa,&abc,&scales);
                (0..rows).map(move|r|(aa[r]*scales[j],abc[j][r].as_slice()))
            }).collect();
            super::rs64::normalize(&rows,&eq_table(&random_y[6..]))
        } else if is_y || mode == "rmfe16" {''')
s=s.replace('            mu,\n            batch,','            &mu,\n            batch,')
s=s.replace('            if is_y { &random_y[..4] } else { &random_a[..4] },','            if mode=="rs64" { &random_y[..6] } else if is_y || mode=="rmfe16" { &random_y[..4] } else { &random_a[..4] },')
s=s.replace('    let _ = start;','''    // Compare original ABC openings across different minimum packing widths.
    // Padding adds zero rows, whose multilinear extension contributes 1+r.
    // This accounting is outside all kernel timers.
    let canonical_scale=canonical_y[yb..].iter().fold(O,|v,&r|v*(O+r));
    final_value*=canonical_scale;
    let _ = start;''')
s=s.replace('"normalization_rounds":if mode.starts_with("ordinary"){0}else{4}', '"normalization_rounds":if mode.starts_with("ordinary"){0}else if mode=="rs64"{6}else{4}')
p.write_text(s)
p=Path('benchmarks/axis-rmfe/main.rs');s=p.read_text();a=s.index('    let mut fixtures:');s=s[:a]+'''    let modes_csv=std::env::var("AXIS_BENCH_MODES").unwrap_or_else(|_|"ordinary-current,ordinary,x,y,y-w".into());
    let modes:Vec<&str>=modes_csv.split(',').collect();assert!(!modes.is_empty());
'''+s[a:]
s=s.replace('for mode in ["ordinary-current", "ordinary", "x", "y", "y-w"]','for &mode in &modes').replace('for position in 0..5','for position in 0..modes.len()').replace('let mode = ["ordinary-current", "ordinary", "x", "y", "y-w"][(position + round) % 5];','let mode = modes[(position + round) % modes.len()];')
s=s.replace('"schema":1,','"schema":3,"modes":modes,').replace('"order":"row, high-instance, low-instance; packed-coordinate normalization last"','"order":"rs64 and rmfe16: high visits then rows then low normalization; ordinary-current: visits then rows; ordinary: rows then visits"')
p.write_text(s)
