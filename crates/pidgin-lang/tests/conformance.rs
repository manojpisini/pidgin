use std::path::Path;

use pidgin_lang::bundle::{pack_bundle, verify_bundle};
use pidgin_lang::cas::put_blob_bytes;
use pidgin_lang::context::build_context_plan;
use pidgin_lang::memory::{MemoryTier, check_memory_write_gate, put_memory};
use pidgin_lang::parser::parse_packet;
use pidgin_lang::registry::{load_action_registry, load_safety_rules, load_workflow_registry};
use pidgin_lang::resolver::{ResolutionStatus, ResolverContext, load_aliases, resolve_all};
use pidgin_lang::safety::{SafetyRuleId, check_safety};
use pidgin_lang::validator::schema::validate_schema;
use pidgin_lang::validator::syntax::validate_syntax;

#[test]
fn conformance_end_to_end_suite() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cfg_dir = repo_root.join(".pidgin");
    let actions = load_action_registry(&cfg_dir.join("ACTION_REGISTRY.yaml")).unwrap();
    let safety = load_safety_rules(&cfg_dir.join("SAFETY_RULES.yaml")).unwrap();
    let workflows = load_workflow_registry(&cfg_dir.join("WORKFLOW_REGISTRY.yaml")).unwrap();
    let aliases = load_aliases(&cfg_dir.join("REFERENCE_ALIASES.yaml")).unwrap();

    // 1. Canonicalization invariance (key order & comments)
    let p1 = parse_packet("# c1\n@run c.1\nwf=generic_review\nmode=draft\nin=[a]\nout=[b]").unwrap();
    let p2 = parse_packet("@run c.1\nout=[b]\nin=[a]\nmode=draft\nwf=generic_review").unwrap();
    assert_eq!(p1.canonical_sha256(), p2.canonical_sha256());

    // 2. Extended directives syntax validation
    for pkt in [
        "@delegate d.1\nwf=generic_review\nmode=draft\nparent=c.1\nin=[a]\nout=[b]",
        "@progress p.1\nstatus=\"50%\"",
        "@error e.1\ncode=E_TIMEOUT\nmessage=\"timed out\"",
        "@cancel x.1\nreason=user_abort",
        "@batch b.1\ntasks=[t1,t2]",
    ] {
        let parsed = parse_packet(pkt).unwrap();
        assert!(validate_syntax(&parsed).is_empty(), "failed syntax: {pkt}");
    }

    // 3. Unsupported protocol version rejected
    let bad_ver =
        parse_packet("@run v.99\nv=99\nwf=generic_review\nmode=draft\nin=[a]\nout=[b]").unwrap();
    assert!(!validate_syntax(&bad_ver).is_empty());

    // 4. CAS blob + digest pin + range + bundle + memory conformance
    let tmp = std::env::temp_dir().join(format!("pidgin_conf_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let subject = tmp.join("subject.txt");
    std::fs::write(&subject, b"alpha\nbeta\ngamma\n").unwrap();
    let subject_hash = pidgin_lang::cas::sha256_file(&subject).unwrap();
    let blob = put_blob_bytes(&tmp, b"large payload").unwrap();
    put_memory(&tmp, "k1", MemoryTier::Semantic, "v1", "test", 0.9, Some("1h")).unwrap();

    let pgn_text = format!(
        "@run conf.1\nwf=generic_review\nmode=draft\nin=[file:subject.txt@sha256:{}#L1-2,{},mem:k1]\nout=[notes]\nbudget=[tokens:200,files:5,bytes:1KB]",
        subject_hash, blob.reference
    );
    let packet = parse_packet(&pgn_text).unwrap();
    assert!(validate_syntax(&packet).is_empty());
    assert!(validate_schema(&packet, &workflows).is_empty());
    let sres = check_safety(&packet, &actions, &safety, &workflows);
    assert!(sres.allowed);
    assert!(check_memory_write_gate(&packet, &sres.effective_risk).is_ok());

    let ctx = ResolverContext {
        host_root: tmp.clone(),
        aliases,
        required_inputs: vec![],
    };
    let resolved = resolve_all(&packet, &ctx);
    assert_eq!(
        resolved
            .iter()
            .filter(|r| r.status == ResolutionStatus::Resolved)
            .count(),
        3
    );
    let plan = build_context_plan(&packet, &resolved);
    assert!(!plan.budget_exceeded);

    let bundle = pack_bundle(&pgn_text, &resolved, None, &tmp).unwrap();
    assert!(verify_bundle(&bundle).valid);

    // 5. SG-1 contradiction still blocks
    let bad = parse_packet(
        "@run conf.bad\nwf=generic_review\nmode=draft\nin=[a]\nout=[b]\ndo=[publish]\ndeny=[publish]",
    )
    .unwrap();
    assert!(
        check_safety(&bad, &actions, &safety, &workflows)
            .fired_rules
            .contains(&SafetyRuleId::Sg1)
    );

    let _ = std::fs::remove_dir_all(&tmp);
}
