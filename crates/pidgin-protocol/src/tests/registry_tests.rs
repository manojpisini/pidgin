#[cfg(test)]
#[allow(clippy::module_inception)]
mod registry_tests {

    #[test]
    fn load_workflow_registry_success() {
        let registry: crate::registry::WorkflowRegistry = serde_yaml::from_str(
            "workflows:\n  generic_review:\n    description: Review\n    risk_default: med\n    allowed_modes: [draft, review]\n    required_inputs: []\n    expected_outputs: [review_notes]\n    recommended_executor: claude-code\n    fallback_executor: opencode\n",
        )
        .unwrap();
        assert!(registry.workflows.contains_key("generic_review"));
    }

    #[test]
    fn load_action_registry_success() {
        let registry: crate::registry::ActionRegistry = serde_yaml::from_str(
            "safe: [read, draft]\ncontrolled: [patch]\nhuman_gated: [publish, delete]\n",
        )
        .unwrap();
        assert!(registry.safe.contains(&"read".to_string()));
        assert!(registry.human_gated.contains(&"publish".to_string()));
    }

    #[test]
    fn load_safety_rules_success() {
        let rules: crate::registry::SafetyRules = serde_yaml::from_str(
            "private_paths: [\".env\", \".ssh/\"]\nhuman_required:\n  actions: [publish]\n  risk_levels: [high, crit]\n",
        )
        .unwrap();
        assert!(rules.private_paths.contains(&".env".to_string()));
    }

    #[test]
    fn load_malformed_yaml_returns_error() {
        let bad_yaml = "invalid: [yaml: broken";
        let result = serde_yaml::from_str::<crate::registry::WorkflowRegistry>(bad_yaml);
        assert!(result.is_err());
    }
}
