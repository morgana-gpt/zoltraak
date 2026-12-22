use super::*;
use crate::dsl::legacy::{
    Definition, External, Program, program::LinkComponent, typed::NativeDefinition,
};

impl<C> From<Definition> for ComponentDefinition<C> {
    fn from(value: Definition) -> Self {
        Self::Dsl(value)
    }
}

impl<C> From<NativeDefinition> for ComponentDefinition<C> {
    fn from(value: NativeDefinition) -> Self {
        Self::Native(value)
    }
}

impl<R: Copy> Target<'_, R> {
    pub fn compile<C>(self, config: C, externals: Vec<External>) -> Result<Program>
    where
        R: BuildRegistry<C>,
    {
        let (root, _scope) = self.resolve()?;
        let definitions = self
            .specialize(&config)
            .into_iter()
            .map(|(_, definition)| {
                Ok(match definition {
                    ComponentDefinition::Build(_) => {
                        return Err(Error::Description(
                            "use target.build for affine components".into(),
                        ));
                    }
                    ComponentDefinition::Dsl(definition) => LinkComponent::Dsl(definition),
                    ComponentDefinition::Native(definition) => LinkComponent::Native(definition),
                })
            })
            .chain(
                externals
                    .into_iter()
                    .map(|external| Ok(LinkComponent::External(external))),
            )
            .collect::<Result<_>>()?;
        if let Some(symbol) =
            LINK_CONTEXT.with(|context| context.borrow().as_ref().unwrap().missing)
        {
            return Err(Error::Description(format!(
                "component {symbol} is not in the selected registry"
            )));
        }
        Program::link(root, definitions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsl::typed::{ComponentBuilder, Config, component};

    #[component(inputs = 0)]
    fn root<'scope>(b: &mut impl ComponentBuilder<'scope, 64, Config>) {
        b.receive(&[]);
    }

    #[component(inputs = 0)]
    fn first<'scope>(b: &mut impl ComponentBuilder<'scope, 64, Config>) {
        b.receive(&[]);
    }

    #[component(inputs = 0)]
    fn second<'scope>(b: &mut impl ComponentBuilder<'scope, 64, Config>) {
        b.receive(&[]);
    }

    #[test]
    fn nested_pins_take_priority_over_earlier_automatic_ids() {
        let inner = component_registry!(first as first_symbol = 1 - 1,);
        let registry = component_registry!(root as entry_symbol, ...inner, second,);
        assert_eq!(
            registry.names::<3>(),
            ["first_symbol", "entry_symbol", "second"]
        );
        assert_eq!(registry.id(ComponentId::new(first::ID)), 0);
        let linked = registry.target(root::ID).compile((), vec![]).unwrap();
        assert_eq!(linked.source.entry, 1);
        assert_eq!(linked.source.components.len(), 3);
    }

    #[test]
    fn conflicting_pins_across_nested_registries_are_rejected() {
        let inner = component_registry!(first = 0,);
        let registry = component_registry!(...inner, second = 0,);
        let error = registry
            .target(first::ID)
            .compile((), vec![])
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("::first"));
        assert!(error.contains("::second"));
        assert!(error.contains("both pin ID 0"));
    }

    #[component]
    fn permutation((): ()) -> NativeDefinition {
        NativeDefinition::from_relation(
            crate::description::Relation::Keccak,
            25..50,
            0..25,
            crate::native_witness!(zoltraak_witness_runtime::keccak_f_frame),
        )
    }

    #[component(inputs = 25)]
    fn calls_native<'scope>(
        (): (),
        builder: &mut impl crate::dsl::typed::ComponentBuilder<'scope, 64, crate::dsl::typed::Config>,
    ) {
        use self::permutation as renamed;
        let args = builder.input_words::<25>();
        let returns = builder.call::<25>(&id!(renamed), &args);
        builder.return_words(&returns);
    }

    #[test]
    fn native_component_links_before_its_caller_and_runs_without_a_host() {
        let registry = component_registry!(calls_native, permutation = 0,);
        let linked = registry
            .target(calls_native::ID)
            .compile((), vec![])
            .unwrap();
        let args = [7; 25];
        let execution = linked
            .run(1, &args, |_, _, _, _| panic!("unexpected advice"))
            .unwrap();
        let frame = zoltraak_witness_runtime::keccak_f_frame(args);
        assert_eq!(execution.outputs, frame[..25]);
        assert_eq!(execution.frames[0], [frame.to_vec()]);
        let source = linked.rust_witness(0, &registry.names::<2>()).unwrap();
        assert!(source.contains("witness_native_0(h, 1,"));
        assert!(!source.contains("h.external("));

        use self::permutation as renamed;
        component_registry!(SWAPPED: [calls_native = 0, permutation = 1]);
        assert_eq!(literal_id!(SWAPPED; renamed), 1);
        let linked = SWAPPED
            .target(calls_native::ID)
            .compile((), vec![])
            .unwrap();
        let execution = linked
            .run(0, &args, |_, _, _, _| panic!("unexpected advice"))
            .unwrap();
        assert_eq!(execution.outputs, frame[..25]);
        assert_eq!(execution.frames[1], [frame.to_vec()]);

        let incomplete = component_registry!(calls_native,);
        let error = incomplete
            .target(calls_native::ID)
            .compile((), vec![])
            .err()
            .unwrap();
        assert!(error.to_string().contains(permutation::ID));
    }
}
