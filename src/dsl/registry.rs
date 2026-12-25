//! Explicit linking of annotated component constructors.

use crate::{Error, Result};
use std::cell::RefCell;
use std::collections::BTreeMap;

struct LinkContext {
    ids: BTreeMap<&'static str, usize>,
    handles: BTreeMap<usize, super::build::AffineUN>,
    missing: Option<&'static str>,
}

thread_local! {
    static LINK_CONTEXT: RefCell<Option<LinkContext>> = const { RefCell::new(None) };
}

struct RegistryScope(Option<LinkContext>);

impl RegistryScope {
    fn enter(ids: BTreeMap<&'static str, usize>) -> Self {
        Self(LINK_CONTEXT.with(|current| {
            current.replace(Some(LinkContext {
                ids,
                handles: BTreeMap::new(),
                missing: None,
            }))
        }))
    }
}

impl Drop for RegistryScope {
    fn drop(&mut self) {
        LINK_CONTEXT.with(|current| current.replace(self.0.take()));
    }
}

/// Resolve a symbolic component ID to its constant affine handle.
#[doc(hidden)]
pub fn component_word(symbol: &'static str) -> super::build::AffineUN {
    bound_id(linked_component_id(symbol))
}

pub(super) fn bound_id(id: usize) -> super::build::AffineUN {
    LINK_CONTEXT.with(|ctx| ctx.borrow().as_ref().unwrap().handles[&id])
}

/// Fixed backend ports use dense tensor indices, while discovery routes by ID.
/// Handles are keyed by each distinct body's primary ID, in tensor order.
pub(super) fn port_index(id: usize) -> usize {
    LINK_CONTEXT.with(|ctx| {
        let ctx = ctx.borrow();
        let linked = ctx
            .as_ref()
            .expect("custom port requires a linked registry");
        linked
            .handles
            .keys()
            .position(|&key| key == id)
            .expect("custom port requires a registered ID")
    })
}

#[doc(hidden)]
pub fn linked_component_id(symbol: &'static str) -> usize {
    LINK_CONTEXT.with(|context| {
        let mut context = context.borrow_mut();
        let context = context
            .as_mut()
            .expect("component ID lookup requires a linked registry");
        if let Some(&id) = context.ids.get(symbol) {
            id
        } else {
            // Allow this constructor to finish so the linker can return a diagnostic.
            context.missing.get_or_insert(symbol);
            *context.ids.values().next().unwrap()
        }
    })
}

#[derive(Clone, Copy)]
pub struct ComponentId(&'static str);

impl From<&'static str> for ComponentId {
    fn from(name: &'static str) -> Self {
        Self::new(name)
    }
}

impl ComponentId {
    #[doc(hidden)]
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }

    const fn same(self, other: Self) -> bool {
        let a = self.0.as_bytes();
        let b = other.0.as_bytes();
        if a.len() != b.len() {
            return false;
        }
        let mut i = 0;
        while i < a.len() {
            if a[i] != b[i] {
                return false;
            }
            i += 1;
        }
        true
    }
}

#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct RegisteredComponent {
    id: ComponentId,
    symbol: &'static str,
    pinned: Option<(usize, usize)>,
}

/// A component constructor specialized for the program configuration.
pub type ComponentDefinition<C> =
    fn(&C, super::build::BuildPass<'_>) -> super::build::BuiltComponent;

impl RegisteredComponent {
    pub const fn new(
        id: ComponentId,
        symbol: &'static str,
        pinned: Option<(usize, usize)>,
    ) -> Self {
        Self { id, symbol, pinned }
    }
}

/// Implemented by `#[component]` for configurations satisfying the component's bounds.
/// Metadata queries work without a configuration. Only construction needs the capability.
///
/// ```compile_fail,E0277
/// use rcs::dsl::build::{Builder, component, component_registry, literal_id};
/// trait Memory { const ADDRESS_N: usize; }
/// #[component(unconstr_inputs = [C::ADDRESS_N])]
/// fn read<C: Memory>(_: &mut Builder<C>) {}
/// component_registry!(RAM: [read]);
/// const READ: usize = literal_id!(RAM; read);
/// // The default config implements Config but does not implement Memory.
/// let _ = RAM.target(read::ID).build(&());
/// ```
pub trait BuildComponent<C> {
    fn definition(config: &C) -> ComponentDefinition<C>;
}

/// A zero-sized description of how to instantiate the entries in declaration order.
#[doc(hidden)]
pub trait BuildRegistry<C> {
    fn definitions(&self, config: &C, out: &mut Vec<ComponentDefinition<C>>);
}

impl<C, T: BuildComponent<C>> BuildRegistry<C> for std::marker::PhantomData<fn() -> T> {
    fn definitions(&self, config: &C, out: &mut Vec<ComponentDefinition<C>>) {
        out.push(T::definition(config));
    }
}

impl<C> BuildRegistry<C> for () {
    fn definitions(&self, _: &C, _: &mut Vec<ComponentDefinition<C>>) {}
}

impl<C, H: BuildRegistry<C>, T: BuildRegistry<C>> BuildRegistry<C> for (H, T) {
    fn definitions(&self, config: &C, out: &mut Vec<ComponentDefinition<C>>) {
        self.0.definitions(config, out);
        self.1.definitions(config, out);
    }
}

#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct MetadataOnly;

#[doc(hidden)]
#[derive(Clone, Copy)]
pub enum RegistryEntry<'a> {
    Component(RegisteredComponent),
    Registry(ComponentRegistry<'a, MetadataOnly>),
}

/// R describes the component list, independently of the program configuration.
#[derive(Clone, Copy)]
pub struct ComponentRegistry<'a, R> {
    #[doc(hidden)]
    pub entries: &'a [RegistryEntry<'a>],
    #[doc(hidden)]
    pub constructors: R,
}

/// Allow both integer expressions and inclusive ranges in const registries.
#[doc(hidden)]
pub struct Pin<T>(pub T);
impl Pin<usize> {
    pub const fn bounds(self) -> (usize, usize) {
        (self.0, self.0)
    }
}
impl Pin<std::ops::RangeInclusive<usize>> {
    pub const fn bounds(self) -> (usize, usize) {
        (*self.0.start(), *self.0.end())
    }
}

enum Conflict {
    Empty(ComponentId),
    Overlap(ComponentId, ComponentId, usize),
}

impl<'a, R: Copy> ComponentRegistry<'a, R> {
    #[doc(hidden)]
    pub const fn metadata(self) -> ComponentRegistry<'a, MetadataOnly> {
        ComponentRegistry {
            entries: self.entries,
            constructors: MetadataOnly,
        }
    }

    const fn declarations(self) -> usize {
        let mut count = 0;
        let mut i = 0;
        while i < self.entries.len() {
            count += match self.entries[i] {
                RegistryEntry::Component(_) => 1,
                RegistryEntry::Registry(registry) => registry.declarations(),
            };
            i += 1;
        }
        count
    }

    pub const fn is_empty(self) -> bool {
        self.len() == 0
    }

    const fn entry(self, mut index: usize) -> RegisteredComponent {
        let mut i = 0;
        while i < self.entries.len() {
            match self.entries[i] {
                RegistryEntry::Component(component) => {
                    if index == 0 {
                        return component;
                    }
                    index -= 1;
                }
                RegistryEntry::Registry(registry) => {
                    let len = registry.declarations();
                    if index < len {
                        return registry.entry(index);
                    }
                    index -= len;
                }
            }
            i += 1;
        }
        panic!("component registry index");
    }

    const fn first(self, i: usize) -> bool {
        let id = self.entry(i).id;
        let mut j = 0;
        while j < i {
            if self.entry(j).id.same(id) {
                return false;
            }
            j += 1;
        }
        true
    }

    /// Number of distinct component bodies, regardless of dispatch aliases.
    pub const fn len(self) -> usize {
        let mut count = 0;
        let mut i = 0;
        let n = self.declarations();
        while i < n {
            if self.first(i) {
                count += 1;
            }
            i += 1;
        }
        count
    }

    pub const fn validate(self) {
        match self.conflict() {
            None => {}
            Some(Conflict::Empty(_)) => panic!("empty component ID range"),
            Some(Conflict::Overlap(..)) => panic!("overlapping component IDs"),
        }
    }

    const fn conflict(self) -> Option<Conflict> {
        let len = self.declarations();
        let mut i = 0;
        while i < len {
            let entry = self.entry(i);
            if let Some((lo, hi)) = entry.pinned {
                if lo > hi {
                    return Some(Conflict::Empty(entry.id));
                }
                let mut j = 0;
                while j < i {
                    let other = self.entry(j);
                    if let Some((a, b)) = other.pinned {
                        if a <= hi && lo <= b && !other.id.same(entry.id) {
                            return Some(Conflict::Overlap(
                                other.id,
                                entry.id,
                                if a > lo { a } else { lo },
                            ));
                        }
                    }
                    j += 1;
                }
            }
            i += 1;
        }
        None
    }

    const fn primary_pin(self, symbol: ComponentId) -> Option<usize> {
        let mut result = None;
        let mut i = 0;
        let n = self.declarations();
        while i < n {
            let entry = self.entry(i);
            if let Some((lo, _)) = entry.pinned {
                if entry.id.same(symbol) {
                    result = Some(match result {
                        Some(old) if old < lo => old,
                        _ => lo,
                    });
                }
            }
            i += 1;
        }
        result
    }

    // Skip entire pinned intervals, including overlapping or unsorted ranges.
    const fn free(self, mut next: usize) -> Option<usize> {
        let mut i = 0;
        let n = self.declarations();
        while i < n {
            if let Some((lo, hi)) = self.entry(i).pinned {
                if lo <= next && next <= hi {
                    if hi == usize::MAX {
                        return None;
                    }
                    next = hi + 1;
                    i = 0;
                    continue;
                }
            }
            i += 1;
        }
        Some(next)
    }

    /// The smallest fixed ID wins. Only wholly unpinned components consume
    /// automatic IDs, in order of first introduction across nested bundles.
    pub const fn id(self, symbol: ComponentId) -> usize {
        self.find(symbol)
            .expect("component is absent or no dispatch ID is available")
    }

    const fn find(self, symbol: ComponentId) -> Option<usize> {
        if let Some(pin) = self.primary_pin(symbol) {
            return Some(pin);
        }
        let mut i = 0;
        let mut next = 0;
        let n = self.declarations();
        while i < n {
            let id = self.entry(i).id;
            if self.first(i) && self.primary_pin(id).is_none() {
                let Some(free) = self.free(next) else {
                    return None;
                };
                if id.same(symbol) {
                    return Some(free);
                }
                if free == usize::MAX {
                    return None;
                }
                next = free + 1;
            }
            i += 1;
        }
        None
    }

    // Both tables are dense and ordered by primary ID, like BuiltProgram.
    const fn table<const N: usize>(self, symbols: bool) -> [&'static str; N] {
        self.validate();
        assert!(N == self.len(), "component table size");
        let mut names = [""; N];
        let mut ids = [0; N];
        let mut used = 0;
        let mut i = 0;
        let n = self.declarations();
        while i < n {
            if self.first(i) {
                let entry = self.entry(i);
                let id = self.id(entry.id);
                let mut j = used;
                while j > 0 && ids[j - 1] > id {
                    names[j] = names[j - 1];
                    ids[j] = ids[j - 1];
                    j -= 1;
                }
                names[j] = if symbols { entry.id.0 } else { entry.symbol };
                ids[j] = id;
                used += 1;
            }
            i += 1;
        }
        names
    }

    pub const fn names<const N: usize>(self) -> [&'static str; N] {
        self.table(false)
    }
    pub const fn symbols<const N: usize>(self) -> [&'static str; N] {
        self.table(true)
    }

    pub fn target(self, root: impl Into<ComponentId>) -> Target<'a, R> {
        Target {
            registry: self,
            root: root.into(),
        }
    }
}

pub struct Target<'a, R> {
    registry: ComponentRegistry<'a, R>,
    root: ComponentId,
}

struct Resolved {
    symbol: &'static str,
    constructor: usize,
    ranges: Vec<(usize, usize)>,
}

impl<R: Copy> Target<'_, R> {
    fn resolve(&self) -> Result<Vec<Resolved>> {
        if let Some(conflict) = self.registry.conflict() {
            return Err(Error::Description(match conflict {
                Conflict::Empty(id) => format!("empty component ID range for {}", id.0),
                Conflict::Overlap(a, b, id) => {
                    format!("components {} and {} both pin ID {id}", a.0, b.0)
                }
            }));
        }
        let mut groups = BTreeMap::new();
        for i in 0..self.registry.declarations() {
            let entry = self.registry.entry(i);
            let group = groups.entry(entry.id.0).or_insert_with(|| Resolved {
                symbol: entry.id.0,
                constructor: i,
                ranges: Vec::new(),
            });
            if let Some(range) = entry.pinned {
                group.ranges.push(range);
            }
        }
        let mut groups: Vec<_> = groups.into_values().collect();
        groups.sort_unstable_by_key(|g| g.constructor);
        let mut next = Some(0);
        for group in &mut groups {
            if group.ranges.is_empty() {
                let id = next
                    .and_then(|n| self.registry.free(n))
                    .ok_or_else(|| Error::Description("no free component ID".into()))?;
                next = id.checked_add(1);
                group.ranges.push((id, id));
            } else {
                group.ranges.sort_unstable();
                group.ranges.dedup_by(|later, earlier| {
                    if later.0 > earlier.1.saturating_add(1) {
                        return false;
                    }
                    earlier.1 = earlier.1.max(later.1);
                    true
                });
            }
        }
        groups.sort_unstable_by_key(|g| g.ranges[0].0);
        Ok(groups)
    }

    fn specialize<C>(&self, config: &C) -> Vec<ComponentDefinition<C>>
    where
        R: BuildRegistry<C>,
    {
        let mut defs = Vec::with_capacity(self.registry.declarations());
        self.registry.constructors.definitions(config, &mut defs);
        assert_eq!(
            defs.len(),
            self.registry.declarations(),
            "registry constructor count"
        );
        defs
    }
}

pub(super) fn bind_ids<C: super::build::Config>(builder: &mut super::build::Builder<C>) {
    LINK_CONTEXT.with(|ctx| {
        let mut ctx = ctx.borrow_mut();
        let ctx = ctx.as_mut().expect("component requires linked registry");
        let n = C::COMPONENT_ID_BITS;
        let mut words = vec![0; n.div_ceil(64)];
        // Preserve numeric handle order even for sparse primary IDs.
        let mut primary: Vec<_> = ctx.ids.values().copied().collect();
        primary.sort_unstable();
        ctx.handles = primary
            .into_iter()
            .map(|i| {
                words[0] = i as u64;
                (i, builder.constant(n, &words))
            })
            .collect();
    });
}

impl<R: Copy> Target<'_, R> {
    fn linked<C: super::build::Config>(&self) -> Result<(Vec<Resolved>, usize, RegistryScope)> {
        let groups = self.resolve()?;
        let root = groups
            .iter()
            .position(|g| g.symbol == self.root.0)
            .ok_or_else(|| {
                Error::Description(format!(
                    "target {} is not in the component registry",
                    self.root.0
                ))
            })?;
        let n = C::COMPONENT_ID_BITS;
        if n == 0 || n > super::build::uint::MAX_BITS {
            return Err(Error::Description(format!(
                "unsupported component ID width U<{n}>"
            )));
        }
        if n < usize::BITS as usize && groups.iter().any(|g| g.ranges.last().unwrap().1 >= 1 << n) {
            return Err(Error::Description(
                "component ID width cannot represent registry".into(),
            ));
        }
        let scope =
            RegistryScope::enter(groups.iter().map(|g| (g.symbol, g.ranges[0].0)).collect());
        Ok((groups, root, scope))
    }

    /// Inspect just the selected constructor, with the registry's real IDs
    /// and call convention. Supply one bool per encountered decision in order.
    /// No other component is built and no executable program is produced.
    pub fn preview<C: super::build::Config>(
        self,
        config: &C,
        choices: &[bool],
    ) -> Result<super::build::BuiltComponent>
    where
        R: BuildRegistry<C>,
    {
        let (groups, root, _scope) = self.linked::<C>()?;
        let group = &groups[root];
        let build = self.specialize(config)[group.constructor];
        let component = build(
            config,
            super::build::BuildPass {
                ids: super::build::ComponentIds(&group.ranges),
                choices: Some(choices),
                cache: &mut Default::default(),
            },
        );
        check_links()?;
        if choices.len() != component.decisions().len() {
            return Err(Error::Description(format!(
                "preview expected {} decisions, received {}",
                component.decisions().len(),
                choices.len()
            )));
        }
        Ok(component)
    }

    pub fn build<C: super::build::Config>(self, config: &C) -> Result<super::build::BuiltProgram>
    where
        R: BuildRegistry<C>,
    {
        let (groups, root, _scope) = self.linked::<C>()?;
        let mut cache = super::build::AffineCache::default();
        let definitions = self.specialize(config);
        let mut families = Vec::with_capacity(groups.len());
        for group in &groups {
            let build = definitions[group.constructor];
            let ids = super::build::ComponentIds(&group.ranges);
            let paths = super::build::dag::replay(group.symbol, |prefix| {
                let component = build(
                    config,
                    super::build::BuildPass {
                        ids,
                        choices: Some(prefix),
                        cache: &mut cache,
                    },
                );
                check_links()?;
                Ok(component)
            })?;
            if paths[0].custom().is_some() && ids.single().is_none() {
                return Err(Error::Description(
                    "custom component requires a single dispatch ID".into(),
                ));
            }
            families.push((group.symbol, paths));
        }
        let dispatch = groups.into_iter().map(|g| g.ranges).collect();
        Ok(super::build::BuiltProgram::link_paths(
            root, families, dispatch,
        ))
    }
}

fn check_links() -> Result<()> {
    if let Some(symbol) = LINK_CONTEXT.with(|c| c.borrow().as_ref().unwrap().missing) {
        return Err(Error::Description(format!(
            "unregistered component {symbol}"
        )));
    }
    Ok(())
}

/// Resolves a component in the registry selected for this build and
/// constructs a constant word for the circuit's word type.
#[macro_export]
macro_rules! id {
    ($($name:ident)::+) => { $crate::dsl::registry::component_word($($name)::+::ID) };
}

/// Resolve an index in an explicit registry, or in the active link scope.
#[macro_export]
macro_rules! literal_id {
    (linked $($name:ident)::+) => {
        $crate::dsl::registry::linked_component_id($($name)::+::ID)
    };
    ($registry:expr; $($name:ident)::+) => {
        const { $registry.id($crate::dsl::registry::ComponentId::new($($name)::+::ID)) }
    };
}

/// Declare a reusable bundle with `component_registry!(pub BUNDLE: [foo, bar])`.
/// A bare list returns an anonymous registry. Both specialize at build time.
#[macro_export]
macro_rules! component_registry {
    ($vis:vis $name:ident : [$($entries:tt)*] $(,)?) => {
        $crate::component_registry!(@entries [$vis $name] [] $($entries)* ,);
    };
    (@entries $mode:tt [$($out:tt)*] ,) => {
        $crate::component_registry! { @entries $mode [$($out)*] }
    };
    // Named bundles hide component types, including private ones, behind a marker.
    (@entries [$vis:vis $name:ident] [$(($meta:expr, $ty:ty, $ctor:expr))*]) => {
        #[doc(hidden)]
        #[derive(Clone, Copy)]
        #[allow(non_camel_case_types)]
        $vis struct $name {}
        $vis const $name: $crate::dsl::registry::ComponentRegistry<'static, $name> =
            $crate::dsl::registry::ComponentRegistry { entries: &[$($meta,)*], constructors: $name {} };
        impl<__Config> $crate::dsl::registry::BuildRegistry<__Config> for $name
        where $($ty: $crate::dsl::registry::BuildRegistry<__Config>,)*
        {
            fn definitions(&self, config: &__Config, out: &mut ::std::vec::Vec<$crate::dsl::registry::ComponentDefinition<__Config>>) {
                $($crate::dsl::registry::BuildRegistry::definitions(&$ctor, config, out);)*
            }
        }
    };
    (@entries [] [$(($meta:expr, $ty:ty, $ctor:expr))*]) => {
        $crate::dsl::registry::ComponentRegistry {
            entries: &[$($meta,)*],
            constructors: $crate::component_registry!(@list $($ctor,)*),
        }
    };
    (@list) => { () };
    (@list $head:expr, $($rest:expr,)*) => {
        ($head, $crate::component_registry!(@list $($rest,)*))
    };
    (@entries $mode:tt [$($out:tt)*] ...$registry:path, $($rest:tt)*) => {
        $crate::component_registry! { @entries $mode [$($out)* (
            $crate::dsl::registry::RegistryEntry::Registry($registry.metadata()),
            $registry,
            $registry.constructors
        )] $($rest)* }
    };
    (@entries $mode:tt [$($out:tt)*] $($name:ident)::+ $(as $symbol:ident)? $(= $pin:expr)?, $($rest:tt)*) => {
        $crate::component_registry! { @entries $mode [$($out)* (
            $crate::dsl::registry::RegistryEntry::Component($crate::dsl::registry::RegisteredComponent::new(
                $crate::dsl::registry::ComponentId::new($($name)::+::ID),
                $crate::component_registry!(@symbol $($name)::+; $($symbol)?),
                $crate::component_registry!(@pin $($name)::+; $($pin)?),
            )),
            ::core::marker::PhantomData<fn() -> $($name)::+>,
            ::core::marker::PhantomData::<fn() -> $($name)::+>
        )] $($rest)* }
    };
    (@symbol $($name:ident)::+; $symbol:ident) => { stringify!($symbol) };
    (@symbol $($name:ident)::+;) => { $($name)::+::SYMBOL };
    (@pin $($name:ident)::+; $pin:expr) => { Some($crate::dsl::registry::Pin($pin).bounds()) };
    (@pin $($name:ident)::+;) => { match $($name)::+::PINNED_ID {
        Some(id) => Some((id, id)), None => None,
    } };
    (@entries $mode:tt [$($out:tt)*] $($rest:tt)+) => {
        compile_error!("expected component [as symbol] [= ID] or ...registry, followed by a comma")
    };
    ($($entries:tt)*) => { $crate::component_registry!(@entries [] [] $($entries)* ,) };
}
