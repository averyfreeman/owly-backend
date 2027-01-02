use super::*;

const USER_LOCAL_AI_BIZ_PROMPT: &str = "I'd like to create a business that sets up AI automation for local businesses. Target audiences will be both internal and external - create separate prompts for each. Deadline is ASAP. Will need to market online via Google Adsense, local-focused publications and social media channels, and YouTube. Marketing materials will be synthesized from documentation, and needs to include short-run videos or animations showcasing its abilities. Startup will need financial projections, such as break-even, NPV, estimated initial profit/loss, and balance sheet. Business accounts online should include github organization (for issues + feedback + roadmap), dedicated org subreddit, substack (for blog posts and feedback), YouTube, Meta/Facebook, X. Support features to include onsite demonstrations and setup. Will require ongoing high-touch support contract with tiers including $15/hour research + phone support $125/mo + reduced on-site hourly at $150/mo, or no contract for $30/hour research + $60/hour phone + $350/hour on-site visit. Tokens to be provided through OpenAI Partnership at passthrough rates + small fee for non-contract, free up to $50/mo and passthrough (no fee) afterwards for support contract subscribers. Provide me a business plan, financials, and a GTM marketing plan of action based on the codebase + documentation at $HOME/build/owly";

const USER_GMAIL_SMS_DEVELOPER_PROMPT: &str = "I have a developer project I’d like to complete: I need a connector that sends emails to my SMS, so I actually see and answer them. Technologies are Gmail (free Gmail account and paid Google Workspace addresses), and Android phone. Can use self-hosted connector. Prefer most cost-effective subscription and text messaging rates, but text message should be able to handle the following conditions: Single keyword responses for trash (or archive), spam and block (one word for both), ignore (mark read and set label for sender’s emails not to hit inbox), two word responses that correspond to labeling all sender’s emails as belonging to a label (with ability to respond “ignore” in the next message to stop sender’s emails from hitting inbox in the future), and handle 3+ word responses as replies automatically. Software / connector should also set up an “away” type auto-message disclosing that emails are sent to text, and responses will be brief by design (customizable, or just leveraging the pre-existing Gmail away-message feature). Mostly language-agnostic, but tend to prefer strongly typed, statically compiled languages like Go, Haskell, C/C++, and Rust if they’re a good fit. No shell interpreter languages (Bash, Zsh, Csh, etc.) except for very small shims, if language is to be interpreted, TypeScript and Python are top choices, equally weighted. Java/Kotlin/Scala and Erlang/Elixir probably out of scope due to heavier VM runtime requirements.";

#[test]
fn developer_gmail_sms_connector_prompt_routes_to_engineering_not_marketing() {
    let res = triage_prompt(
        &TriageRequest {
            prompt: USER_GMAIL_SMS_DEVELOPER_PROMPT.to_string(),
            role_mode: "any".to_string(),
            preferred_focus: None,
            disabled_cut_ids: Vec::new(),
        },
        None,
    );

    assert_eq!(res.active_focus_bucket, BucketId::EngineeringAnalytics);
    assert_eq!(res.resolved_role, "engineering-analytics");
    assert!(!res.used_fallback_default);
    assert!(!res.audience_clash);
    assert!(
        !res.active_buckets
            .iter()
            .any(|b| b.id == BucketId::MarketingSales),
        "developer prompt must not trigger marketing-sales: {:?}",
        res.active_buckets
    );
    assert_eq!(res.suggested_chain.len(), 1);
    assert_eq!(
        res.suggested_chain[0].bucket_id,
        BucketId::EngineeringAnalytics
    );
    assert_eq!(res.suggested_chain[0].auto_role, "engineering-analytics");
    assert_eq!(res.suggested_chain[0].audience, AudienceScope::Internal);
}

#[test]
fn explicit_role_mode_hard_overrides_bucket_audience_skills_and_compiled_prompt() {
    let marketing_like_prompt = "Launch a YouTube and LinkedIn social media marketing campaign with blog posts and adsense.";
    let res = triage_prompt(
        &TriageRequest {
            prompt: marketing_like_prompt.to_string(),
            role_mode: "engineering-analytics".to_string(),
            preferred_focus: None,
            disabled_cut_ids: Vec::new(),
        },
        None,
    );

    assert_eq!(res.tier, TriageTier::AutoRun);
    assert_eq!(res.role_mode_requested, "engineering-analytics");
    assert_eq!(res.resolved_role, "engineering-analytics");
    assert_eq!(res.active_focus_bucket, BucketId::EngineeringAnalytics);
    assert!(!res.used_fallback_default);
    assert!(!res.audience_clash);
    assert_eq!(res.suggested_chain.len(), 1);
    assert_eq!(
        res.suggested_chain[0].bucket_id,
        BucketId::EngineeringAnalytics
    );
    assert_eq!(res.suggested_chain[0].auto_role, "engineering-analytics");
    assert_eq!(res.suggested_chain[0].audience, AudienceScope::Internal);
    assert!(
        !res.suggested_chain[0]
            .compiled_prompt_markdown
            .contains("Marketing Sales"),
        "forced engineering override must not emit marketing objective"
    );
}

#[test]
fn explicit_role_mode_maps_all_nine_canonical_profiles_and_legacy_aliases() {
    let canonical = [
        ("strategy-operations", BucketId::StrategyOperations),
        ("finance", BucketId::Finance),
        ("people-productivity", BucketId::PeopleProductivity),
        ("product-delivery", BucketId::ProductDelivery),
        ("engineering-analytics", BucketId::EngineeringAnalytics),
        ("research-industry", BucketId::ResearchIndustry),
        ("marketing-sales", BucketId::MarketingSales),
        ("legal-quality", BucketId::LegalQuality),
        ("documents-presentation", BucketId::DocumentsPresentation),
    ];
    for (profile_id, expected_bucket) in canonical {
        let res = triage_prompt(
            &TriageRequest {
                prompt: "Help me think through this request.".to_string(),
                role_mode: profile_id.to_string(),
                preferred_focus: None,
                disabled_cut_ids: Vec::new(),
            },
            None,
        );
        assert_eq!(res.active_focus_bucket, expected_bucket);
        assert_eq!(res.resolved_role, profile_id);
        assert_eq!(res.suggested_chain[0].bucket_id, expected_bucket);
        assert!(!res.suggested_chain[0].attached_skills.is_empty());
    }

    let legacy_aliases = [
        (
            "engineering-lead",
            BucketId::EngineeringAnalytics,
            "engineering-analytics",
        ),
        (
            "operations-manager",
            BucketId::StrategyOperations,
            "strategy-operations",
        ),
        ("finance-lead", BucketId::Finance, "finance"),
        ("legal-compliance", BucketId::LegalQuality, "legal-quality"),
        (
            "marketing-director",
            BucketId::MarketingSales,
            "marketing-sales",
        ),
    ];
    for (legacy, expected_bucket, expected_role) in legacy_aliases {
        let res = triage_prompt(
            &TriageRequest {
                prompt: "Help me think through this request.".to_string(),
                role_mode: legacy.to_string(),
                preferred_focus: None,
                disabled_cut_ids: Vec::new(),
            },
            None,
        );
        assert_eq!(res.active_focus_bucket, expected_bucket);
        assert_eq!(res.resolved_role, expected_role);
    }
}

#[test]
fn overloaded_business_prompt_triggers_tier3_with_verbatim_spans_and_dependency_order() {
    let res = triage_prompt(
        &TriageRequest {
            prompt: USER_LOCAL_AI_BIZ_PROMPT.to_string(),
            role_mode: "any".to_string(),
            preferred_focus: None,
            disabled_cut_ids: Vec::new(),
        },
        None,
    );

    assert_eq!(res.tier, TriageTier::OverloadTrimRequired);
    assert!(res.audience_clash);
    assert!(!res.omission_spans.is_empty());

    for cut in &res.omission_spans {
        assert!(cut.verbatim_verified);
        assert_eq!(
            &USER_LOCAL_AI_BIZ_PROMPT[cut.start_byte..cut.end_byte],
            cut.exact_text
        );
    }

    assert_eq!(
        res.suggested_chain[0].bucket_id,
        BucketId::EngineeringAnalytics
    );
    assert_eq!(
        res.suggested_chain.last().unwrap().bucket_id,
        BucketId::MarketingSales
    );
    assert_eq!(
        res.suggested_chain.last().unwrap().audience,
        AudienceScope::External
    );
}

#[test]
fn contradictory_public_and_financial_prompt_triggers_tier3() {
    let prompt = "Write a warm 200-word LinkedIn post announcing our Q3 restructuring and layoff. Include our full Q4 SaaS P&L, cash runway, and break-even numbers so investors know we are raising Series B next month. Also set up an automated customer refund webhook in our API codebase by Friday.";
    let res = triage_prompt(
        &TriageRequest {
            prompt: prompt.to_string(),
            role_mode: "any".to_string(),
            preferred_focus: None,
            disabled_cut_ids: Vec::new(),
        },
        None,
    );
    assert_eq!(res.tier, TriageTier::OverloadTrimRequired);
    assert!(res.audience_clash);
    assert!(res.omission_spans.iter().all(|o| o.verbatim_verified));
}

#[test]
fn two_domain_internal_prompt_auto_splits_cleanly() {
    let prompt = "We're signing a new EU payroll SaaS vendor next week. Check if their 3-year quote saves money versus our current spend, and flag any GDPR or DORA red flags in their DPA before leadership reviews it.";
    let res = triage_prompt(
        &TriageRequest {
            prompt: prompt.to_string(),
            role_mode: "any".to_string(),
            preferred_focus: None,
            disabled_cut_ids: Vec::new(),
        },
        None,
    );
    assert_eq!(res.tier, TriageTier::AutoSplit);
    assert_eq!(res.suggested_chain.len(), 2);
}

#[test]
fn focused_short_email_runs_directly_via_tier1_with_ops_fallback() {
    let prompt = "Polish this short email to our agency letting them know the Q3 webinar date moved from Oct 12 to Oct 19. Keep it warm, direct, and under 80 words.";
    let res = triage_prompt(
        &TriageRequest {
            prompt: prompt.to_string(),
            role_mode: "any".to_string(),
            preferred_focus: None,
            disabled_cut_ids: Vec::new(),
        },
        None,
    );
    assert_eq!(res.tier, TriageTier::AutoRun);
    assert!(res.omission_spans.is_empty());
}

#[test]
fn deterministic_work_product_manifest_aggregates_observed_events() {
    let manifest = build_work_product_manifest(&[
        ObservedStepEvent {
            step_id: "chain-engineering-analytics".into(),
            step_number: 1,
            title: "Engineering Analytics".into(),
            audience: AudienceScope::Internal,
            role: "engineering-analytics".into(),
            status: "done".into(),
            thread_id: Some("thr_1".into()),
            response_markdown: "Synthesized 14 docs.".into(),
            files_touched: Vec::new(),
            actions_performed: Vec::new(),
            scheduled_items: Vec::new(),
            open_items: Vec::new(),
        },
        ObservedStepEvent {
            step_id: "chain-finance".into(),
            step_number: 2,
            title: "Finance".into(),
            audience: AudienceScope::Internal,
            role: "finance".into(),
            status: "paused".into(),
            thread_id: Some("thr_2".into()),
            response_markdown: String::new(),
            files_touched: Vec::new(),
            actions_performed: Vec::new(),
            scheduled_items: vec![WorkProductSchedule {
                id: "sched-1".into(),
                label: "Monthly passthrough invoice audit".into(),
                schedule: "0 9 1 * *".into(),
                source_step: 2,
            }],
            open_items: vec!["Confirm initial startup capital assumption".into()],
        },
    ]);

    assert_eq!(manifest.schema_version, "owly.work_product.v1");
    assert_eq!(manifest.total_steps, 2);
    assert_eq!(manifest.completed_steps, 1);
    assert_eq!(manifest.artifacts.len(), 1);
    assert_eq!(manifest.scheduled_items.len(), 1);
    assert_eq!(manifest.open_items.len(), 2);
}
