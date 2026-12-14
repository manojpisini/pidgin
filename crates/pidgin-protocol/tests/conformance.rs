use std::path::Path;

use pidgin_protocol::bundle::{pack_bundle, verify_bundle};
use pidgin_protocol::cas::put_blob_bytes;
use pidgin_protocol::context::build_context_plan;
use pidgin_protocol::memory::{MemoryTier, check_memory_write_gate, put_memory};
use pidgin_protocol::parser::parse_packet;
use pidgin_protocol::registry::{ActionRegistry, SafetyRules, WorkflowRegistry};
use pidgin_protocol::resolver::{ReferenceAliases, ResolutionStatus, ResolverContext, resolve_all};
use pidgin_protocol::safety::{SafetyRuleId, check_safety};
use pidgin_protocol::validator::schema::validate_schema;
use pidgin_protocol::validator::syntax::validate_syntax;

#[test]
fn conformance_end_to_end_suite() {
    let _repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let actions: ActionRegistry = serde_yaml::from_str(
        "safe: [read, retrieve, summarize, classify, draft, review, score, rank, flag, compare, extract, package, validate, log, index]\ncontrolled: [patch, move, rename, update, append, reindex, optimize, compress, expand, rerank]\nhuman_gated: [publish, send, delete, moderate, archive, credential, approve, reject, promote_memory, change_policy, external_action]\n",
    )
    .unwrap();
    let safety: SafetyRules = serde_yaml::from_str(
        "private_paths: [\".env\", \".env.*\", \"*.key\", \"*.pem\", \".git/\", \"**/secrets/**\", \"**/.ssh/**\"]\nhuman_required:\n  actions: [publish, send, delete, moderate, credential, promote_memory, external_action]\n  risk_levels: [high, crit]\n",
    )
    .unwrap();
    let workflows: WorkflowRegistry = serde_yaml::from_str(
        "workflows:\n  generic_review:\n    description: Review\n    risk_default: med\n    allowed_modes: [draft, review, approval]\n    required_inputs: [primary_subject, source_refs]\n    expected_outputs: [review_notes]\n    recommended_executor: claude-code\n    fallback_executor: opencode\n",
    )
    .unwrap();
    let aliases: ReferenceAliases = serde_yaml::from_str("aliases: {}\ncommon: {}\n").unwrap();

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
    let subject_hash = pidgin_protocol::cas::sha256_file(&subject).unwrap();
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
