//! Explicit linking of annotated component constructors.

use crate::{Error, Result};
use std::cell::RefCell;
use std::collections::BTreeMap;

struct LinkContext {
    ids: BTreeMap<&'static str, usize>,
    handles: Vec<super::build::AffineUN>,
    missing: Option<&'static str>,
}

thread_local! {
    static LINK_CONTEXT: RefCell<Option<LinkContext>> = const { RefCell::new(None) };
}

struct RegistryScope(Option<LinkContext>);

impl RegistryScope {
    fn enter(ids: BTreeMap<&'static str, usize>) -> Self {
        Self(LINK_CONTEXT.with(|current| current.replace(Some(LinkContext { ids, handles: Vec::new(), missing: None }))))
    }
}

impl Drop for RegistryScope {
    fn drop(&mut self) {
        LINK_CONTEXT.with(|current| current.replace(self.0.take()));
    }
}

/// The constant-word constructor used when lowering a symbolic component ID.
pub trait ComponentWord {
    fn constant_component_id(id: usize) -> Self;
}

/// Constructs a constant circuit word in the registry selected for lowering.
#[doc(hidden)]
pub fn component_word<W: ComponentWord>(symbol: &'static str) -> W {
    W::constant_component_id(linked_component_id(symbol))
}

#[doc(hidden)]
pub fn linked_component_id(symbol: &'static str) -> usize {
    LINK_CONTEXT.with(|context| {
        let mut context = context.borrow_mut();
        let context = context.as_mut().expect("component ID lookup requires a linked registry");
        if let Some(&id) = context.ids.get(symbol) {
            id
        } else {
            // Allow this constructor to finish so the linker can return a diagnostic.
            context.missing.get_or_insert(symbol);
            0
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
    pinned: Option<usize>,
}

/// A component constructor specialized for the program configuration.
pub enum ComponentDefinition<C> {
    Build(fn(&C, super::build::BuildPass<'_>) -> super::build::BuiltComponent),
    #[cfg(feature = "legacy-dsl")]
    Dsl(super::legacy::Definition),
    #[cfg(feature = "legacy-dsl")]
    Native(super::legacy::typed::NativeDefinition),
}

impl RegisteredComponent {
    pub const fn new(id: ComponentId, symbol: &'static str, pinned: Option<usize>) -> Self {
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

enum Conflict {
    OutsideTable(ComponentId, usize),
    DuplicateComponent(ComponentId),
    DuplicatePin(ComponentId, ComponentId, usize),
}

impl<'a, R: Copy> ComponentRegistry<'a, R> {
    #[doc(hidden)]
    pub const fn metadata(self) -> ComponentRegistry<'a, MetadataOnly> {
        ComponentRegistry { entries: self.entries, constructors: MetadataOnly }
    }

    pub const fn len(self) -> usize {
        let mut count = 0;
        let mut i = 0;
        while i < self.entries.len() {
            count += match self.entries[i] {
                RegistryEntry::Component(_) => 1,
                RegistryEntry::Registry(registry) => registry.len(),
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
                    let len = registry.len();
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

    pub const fn validate(self) {
        match self.conflict() {
            None => {}
            Some(Conflict::OutsideTable(..)) => panic!("pinned component ID is outside the dense table"),
            Some(Conflict::DuplicateComponent(..)) => panic!("duplicate component in registry"),
            Some(Conflict::DuplicatePin(..)) => panic!("duplicate pinned component ID"),
        }
    }

    const fn conflict(self) -> Option<Conflict> {
        let len = self.len();
        let mut i = 0;
        while i < len {
            let entry = self.entry(i);
            if let Some(id) = entry.pinned {
                if id >= len {
                    return Some(Conflict::OutsideTable(entry.id, id));
                }
            }
            let mut j = 0;
            while j < i {
                let previous = self.entry(j);
                if previous.id.same(entry.id) {
                    return Some(Conflict::DuplicateComponent(entry.id));
                }
                if let (Some(a), Some(b)) = (previous.pinned, entry.pinned) {
                    if a == b {
                        return Some(Conflict::DuplicatePin(previous.id, entry.id, a));
                    }
                }
                j += 1;
            }
            i += 1;
        }
        None
    }

    const fn pinned(self, id: usize) -> bool {
        let mut i = 0;
        let len = self.len();
        while i < len {
            if let Some(pin) = self.entry(i).pinned {
                if pin == id {
                    return true;
                }
            }
            i += 1;
        }
        false
    }

    /// Resolve a named component in the flattened registry.
    pub const fn id(self, symbol: ComponentId) -> usize {
        self.find(symbol).expect("component is not in this registry")
    }

    const fn find(self, symbol: ComponentId) -> Option<usize> {
        let len = self.len();
        let mut i = 0;
        let mut next = 0;
        while i < len {
            let entry = self.entry(i);
            if let Some(pin) = entry.pinned {
                if entry.id.same(symbol) {
                    return Some(pin);
                }
            } else {
                while self.pinned(next) {
                    next += 1;
                }
                if entry.id.same(symbol) {
                    return Some(next);
                }
                next += 1;
            }
            i += 1;
        }
        None
    }

    pub const fn names<const N: usize>(self) -> [&'static str; N] {
        assert!(N == self.len(), "component name table size");
        self.validate();
        let mut names = [""; N];
        let mut i = 0;
        while i < N {
            let entry = self.entry(i);
            names[self.id(entry.id)] = entry.symbol;
            i += 1;
        }
        names
    }

    pub const fn symbols<const N: usize>(self) -> [&'static str; N] {
        assert!(N == self.len(), "component symbol table size");
        self.validate();
        let mut symbols = [""; N];
        let mut i = 0;
        while i < N {
            let component = self.entry(i).id;
            symbols[self.id(component)] = component.0;
            i += 1;
        }
        symbols
    }

    pub fn target(self, root: impl Into<ComponentId>) -> Target<'a, R> {
        Target { registry: self, root: root.into() }
    }
}

pub struct Target<'a, R> {
    registry: ComponentRegistry<'a, R>,
    root: ComponentId,
}

impl<R: Copy> Target<'_, R> {
    fn resolve(&self) -> Result<(u32, RegistryScope)> {
        if let Some(conflict) = self.registry.conflict() {
            let description = match conflict {
                Conflict::OutsideTable(component, id) => {
                    format!("component {} pins ID {id} outside the dense table", component.0)
                }
                Conflict::DuplicateComponent(component) => {
                    format!("component {} is listed more than once", component.0)
                }
                Conflict::DuplicatePin(a, b, id) => {
                    format!("components {} and {} both pin ID {id}", a.0, b.0)
                }
            };
            return Err(Error::Description(description));
        }
        let root = self.registry.find(self.root).ok_or_else(|| {
            Error::Description(format!("target {} is not in the component registry", self.root.0))
        })? as u32;
        let ids = (0..self.registry.len()).map(|i| {
            let id = self.registry.entry(i).id;
            (id.0, self.registry.id(id))
        }).collect();
        Ok((root, RegistryScope::enter(ids)))
    }

    fn specialize<C>(&self, config: &C) -> Vec<(RegisteredComponent, ComponentDefinition<C>)>
    where R: BuildRegistry<C> {
        let mut defs = Vec::with_capacity(self.registry.len());
        self.registry.constructors.definitions(config, &mut defs);
        assert_eq!(defs.len(), self.registry.len(), "registry constructor count");
        let mut entries: Vec<_> = defs.into_iter().enumerate()
            .map(|(i, def)| (self.registry.entry(i), def))
            .collect();
        entries.sort_unstable_by_key(|(entry, _)| self.registry.id(entry.id));
        entries
    }
}

impl ComponentWord for super::build::AffineUN {
    fn constant_component_id(id: usize) -> Self {
        LINK_CONTEXT.with(|ctx| ctx.borrow().as_ref().unwrap().handles[id])
    }
}

pub(super) fn bind_ids<C: super::build::Config>(builder: &mut super::build::Builder<C>) {
    LINK_CONTEXT.with(|ctx| {
        let mut ctx = ctx.borrow_mut();
        let ctx = ctx.as_mut().expect("component requires linked registry");
        let n = C::COMPONENT_ID_BITS;
        let mut words = vec![0; n.div_ceil(64)];
        ctx.handles = (0..ctx.ids.len()).map(|i| {
            words[0] = i as u64;
            builder.constant(n, &words)
        }).collect();
    });
}

impl<R: Copy> Target<'_, R> {
    pub fn build<C: super::build::Config>(self, config: &C) -> Result<super::build::BuiltProgram>
    where R: BuildRegistry<C> {
        let (root, _scope) = self.resolve()?;
        let n = C::COMPONENT_ID_BITS;
        let required = usize::BITS - self.registry.len().saturating_sub(1).leading_zeros();
        if n == 0 || n > super::build::uint::MAX_BITS {
            return Err(Error::Description(format!("unsupported component ID width U<{n}>")));
        }
        if n < required as usize {
            return Err(Error::Description("component ID width cannot represent registry".into()));
        }
        let mut cache = super::build::AffineCache::default();
        let definitions = self.specialize(config);
        let mut construct = |_entry: &RegisteredComponent, definition: &ComponentDefinition<C>, bits, ids| -> Result<_> {
            let build = match definition {
                ComponentDefinition::Build(build) => build,
                #[cfg(feature = "legacy-dsl")]
                _ => return Err(Error::Description(format!("{} requires the legacy compiler", _entry.symbol))),
            };
            let mut slots = super::build::slots::Slots { linked: true, bits, ids, requests: Vec::new() };
            let component = build(config, super::build::BuildPass { cache: &mut cache, slots: &mut slots });
            Ok((component, slots.requests))
        };
        // Discover all endpoints before resolving forward references. Reuse
        // the first build directly for programs without named communication.
        let mut components = Vec::with_capacity(definitions.len());
        let mut declarations = Vec::with_capacity(definitions.len());
        for (entry, definition) in &definitions {
            let (component, requests) = construct(entry, definition, 0, Vec::new())?;
            declarations.push((entry.id.0, requests));
            components.push((entry.id.0, component));
        }
        let (bits, resolved) = super::build::slots::resolve(&declarations)?;
        if declarations.iter().any(|(_, requests)| !requests.is_empty()) {
            components.clear();
            for (((entry, definition), (_, expected)), ids) in definitions.iter().zip(declarations).zip(resolved) {
                let (component, requests) = construct(entry, definition, bits, ids)?;
                if requests != expected {
                    return Err(Error::Description(format!("slot declarations changed between passes in {}", entry.symbol)));
                }
                components.push((entry.id.0, component));
            }
        }
        if let Some(symbol) = LINK_CONTEXT.with(|c| c.borrow().as_ref().unwrap().missing) {
            return Err(Error::Description(format!("unregistered component {symbol}")));
        }
        Ok(super::build::BuiltProgram::link(root as usize, n, bits, components))
    }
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
    (@pin $($name:ident)::+; $pin:expr) => { Some($pin) };
    (@pin $($name:ident)::+;) => { $($name)::+::PINNED_ID };
    (@entries $mode:tt [$($out:tt)*] $($rest:tt)+) => {
        compile_error!("expected component [as symbol] [= ID] or ...registry, followed by a comma")
    };
    ($($entries:tt)*) => { $crate::component_registry!(@entries [] [] $($entries)* ,) };
}

#[cfg(feature = "legacy-dsl")]
#[path = "legacy/link.rs"]
mod legacy_link;
