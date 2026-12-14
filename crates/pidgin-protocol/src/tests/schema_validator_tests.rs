#[cfg(test)]
#[allow(clippy::module_inception)]
mod schema_validator_tests {
    use crate::parser::parse_packet;
    use crate::validator::schema::validate_schema;

    fn load_workflows() -> crate::registry::WorkflowRegistry {
        serde_yaml::from_str(
            "workflows:\n  generic_review:\n    description: Review\n    risk_default: med\n    allowed_modes: [draft, review, approval]\n    required_inputs: [primary_subject, source_refs]\n    expected_outputs: [review_notes]\n    recommended_executor: claude-code\n    fallback_executor: opencode\n",
        )
        .unwrap()
    }

    #[test]
    fn valid_example_packet() {
        let workflows = load_workflows();
        let input = include_str!("../../../../examples/basic/generic_task.pgn");
        let packet = parse_packet(input).unwrap();
        let errors = validate_schema(&packet, &workflows);
        assert!(errors.is_empty());
    }

    #[test]
    fn unknown_workflow() {
        let workflows = load_workflows();
        let input = "@run test.unknown\nwf=totally_made_up\nmode=draft\nin=[a]\nout=[b]";
        let packet = parse_packet(input).unwrap();
        let errors = validate_schema(&packet, &workflows);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, "PGN_E002");
    }

    #[test]
    fn invalid_mode() {
        let workflows = load_workflows();
        let input = "@run test.badmode\nwf=generic_review\nmode=publish_now\nin=[a]\nout=[b]";
        let packet = parse_packet(input).unwrap();
        let errors = validate_schema(&packet, &workflows);
        assert!(errors.iter().any(|e| e.code == "PGN_E003"));
    }

    #[test]
    fn invalid_risk_level() {
        let workflows = load_workflows();
        let input =
            "@run test.badrisk\nwf=generic_review\nmode=draft\nin=[a]\nout=[b]\nrisk=extreme";
        let packet = parse_packet(input).unwrap();
        let errors = validate_schema(&packet, &workflows);
        assert!(errors.iter().any(|e| e.code == "PGN_E004"));
    }
}
