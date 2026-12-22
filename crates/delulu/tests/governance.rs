//! Governance and security artifacts (Stage 9f, spec §4 — release criterion 6).
//!
//! Policy documents rot faster than code, because nothing executes them. These tests are the
//! closest thing to executing them: they check that the artifacts exist, that the commitments the
//! rest of the project leans on are actually written down, and — most importantly — that the
//! things marked `PENDING-PUBLIC` are still marked, rather than having quietly become claims.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel} must exist and be readable: {e}"))
}

/// The governance artifacts Constitution §9 requires all exist.
#[test]
fn the_governance_artifacts_exist() {
    for f in [
        "SECURITY.md",
        "CONTRIBUTING.md",
        "docs/design/STABILITY.md",
        "docs/security/DRILL-001.md",
        "rfcs/README.md",
        "rfcs/0000-template.md",
        ".github/CODEOWNERS",
    ] {
        assert!(root().join(f).exists(), "{f} is required by Constitution §9 / spec §4");
    }
}

/// The licensing artifacts (D27) are load-bearing legal files: without them the project reverts to
/// default copyright and nobody may use it. They must never silently vanish, and the machine-readable
/// declaration must agree with the files — a `Cargo.toml` that claims MIT over an Apache LICENSE is a
/// supply-chain lie the same way a wrong SBOM is.
///
/// D-V2-239 (the owner's word, 2026-11-27): `NOTICE` carries attribution — the copyright line and the
/// original creator — and no obligation of its own. Apache-2.0 §4(d) makes every redistribution carry
/// `NOTICE` and says its contents do not modify the License, so a term written there binds no one and
/// still travels with every copy.
#[test]
fn the_licensing_is_present_and_consistent() {
    for f in ["LICENSE", "NOTICE", "GOVERNANCE.md"] {
        assert!(root().join(f).exists(), "{f} is required — its absence reverts the project to default copyright (D27)");
    }
    let license = read("LICENSE");
    assert!(license.contains("Apache License") && license.contains("Version 2.0"), "LICENSE must be Apache-2.0");
    assert!(license.contains("Jesse Sunil"), "the copyright holder must be named in LICENSE");
    // The workspace manifest's machine-readable licence must match the file on disk.
    assert!(
        read("Cargo.toml").contains("license = \"Apache-2.0\""),
        "Cargo.toml must declare the same licence the LICENSE file grants"
    );
    // NOTICE carries the attribution Apache §4(d) propagates, and nothing else.
    let notice = read("NOTICE");
    assert!(notice.contains("Copyright") && notice.contains("Jesse Sunil"), "NOTICE must record the copyright holder");
    assert!(notice.contains("originally created by Jesse Sunil"), "NOTICE must record the original creator");
    for term in ["must not be removed", "must be released"] {
        assert!(!notice.contains(term), "NOTICE states an obligation the licence does not have: `{term}` (D-V2-239)");
    }
}

/// SECURITY.md carries the substance, not just a heading: a disclosure window, a severity rubric
/// with every level, and the runbook's phases.
#[test]
fn the_security_policy_is_substantive() {
    let s = read("SECURITY.md");
    assert!(s.contains("90 days"), "the coordinated-disclosure default must be stated");
    for sev in ["Critical", "High", "Medium", "Low"] {
        assert!(s.contains(sev), "the severity rubric must define `{sev}`");
    }
    for phase in ["Receipt", "Containment", "Fix", "Release", "Advisory", "Retrospective"] {
        assert!(s.contains(phase), "the patch runbook must include the `{phase}` phase");
    }
    // The rubric must say what is NOT a vulnerability — a policy that only lists what counts wastes
    // reporters' time on the boundaries it never drew.
    assert!(s.contains("not a vulnerability"), "the out-of-scope section must be present");
}

/// CRITERION 6: the runbook has been REHEARSED, and the drill record contains a real timeline and a
/// retrospective. A runbook nobody has executed is a document, not a process.
#[test]
fn criterion6_the_patch_runbook_has_been_rehearsed() {
    let s = read("SECURITY.md");
    assert!(s.contains("rehearsed") && s.contains("DRILL-001"), "SECURITY.md must link the drill that rehearsed it");

    let d = read("docs/security/DRILL-001.md");
    assert!(d.contains("Timeline"), "the drill must record a timeline");
    assert!(d.contains("staged"), "the drill must state that the vulnerability was staged");
    assert!(
        d.contains("Retrospective") && d.contains("why the tests did not catch"),
        "the drill must answer the only question that matters: why the tests missed it"
    );
    // The drill's finding was that the whole suite passed with a bypass planted. If that sentence
    // ever disappears, the record has been sanitised.
    assert!(
        d.contains("entire 875-test suite passed"),
        "the drill must keep stating that the full suite was blind to the staged vulnerability"
    );
    assert!(d.contains("not yet taken"), "the drill must keep its open actions open rather than quietly closing them");
}

/// The contribution policy exists and carries the clauses that matter — especially the ones that
/// constrain this project's own way of working.
///
/// The clauses changed on 2026-08-03 by ruling of the project lead: **anyone may maintain and
/// develop DeluluLang — human, AI, or any other kind of party** — and every rule now keys on the
/// CHANGE rather than on who or what authored it. The substance was not weakened; each kind-blind
/// clause is stricter, because a rule applied to one kind of author leaves the rest unexamined.
#[test]
fn the_contribution_policy_binds_this_project_too() {
    let c = read("CONTRIBUTING.md");
    assert!(c.contains("names its author"), "authorship must be attributed — for everyone");
    assert!(c.contains("sponsor"), "a named sponsor must be accountable");
    assert!(
        c.contains("not the\n   author") || c.contains("not the author") || c.contains("sponsor is not"),
        "the sponsor must be someone other than the author — that is the independence the rule buys"
    );
    assert!(c.contains("say-so of its own author"), "no change may merge on the say-so of its own author");
    assert!(c.contains("Stage-5 isolation profiles"), "ALL contributed code runs under the project's own isolation");
    assert!(c.contains("never merge one"), "unattended automation must never hold merge authority — Constitution §9");
}

/// **No governance document may reintroduce a kind-of-party trust hierarchy.**
///
/// Constitution invariant 24 rejects such hierarchies as *"discriminatory and fragile"*, and no
/// decision path in the Guard reads the kind of a grant holder. For a long time the governance
/// documents did the opposite anyway — the policy was restated in **six** places and five of them
/// said *"a named **human** sponsor per **AI-authored** PR"*, so the constitution contradicted its
/// own invariant. Fixing one file would have left the other five to drift back.
///
/// This is the campaign's recurring shape once more: a claim restated by hand in many documents
/// falls out of step with the one that defines it. So the gate reads **all** of them, and fails on
/// the phrasings that encode the hierarchy rather than trusting any single file to stay correct.
#[test]
fn no_governance_document_makes_a_rule_depend_on_the_kind_of_party() {
    // Phrases that only exist to make a REQUIREMENT apply to one kind of author.
    const BANNED: &[&str] = &[
        "named human sponsor",
        "human sponsor accountable",
        "No unsupervised autonomous PRs",
        "AI-submitted code runs only",
        "A human decides it is submitted",
    ];
    // Where the policy is stated or summarised. A new restatement belongs in this list.
    const RESTATED_IN: &[&str] =
        &["CONTRIBUTING.md", "GOVERNANCE.md", "docs/design/CONSTITUTION.md", "docs/archive/v1/design/LANGUAGE_SPECIFICATION.md"];

    let mut violations: Vec<String> = Vec::new();
    for file in RESTATED_IN {
        let text = read(file);
        for phrase in BANNED {
            // A document may QUOTE the old wording to record that it changed; what it may not do is
            // state it as current. The historical form always names the date it stopped being true.
            for (n, line) in text.lines().enumerate() {
                if line.contains(phrase)
                    && !line.contains("2026-08-03")
                    && !line.contains("previously")
                    && !line.contains("used to")
                    && !line.contains("Until")
                {
                    violations.push(format!("{file}:{} states `{phrase}` as current", n + 1));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "a governance rule may not depend on the KIND of the party it applies to \
         (Constitution invariant 24):\n  {}",
        violations.join("\n  ")
    );

    // And the positive direction: the welcome must actually be stated, not merely implied by the
    // absence of a prohibition.
    for file in ["CONTRIBUTING.md", "GOVERNANCE.md", "docs/design/CONSTITUTION.md"] {
        let text = read(file);
        assert!(
            text.contains("human, AI, or any other kind of party"),
            "{file} must state plainly who may contribute and maintain"
        );
    }
}

/// The RFC template keeps the two analyses the constitution requires: irreducibility for core
/// changes, entrenchment for §1/§2/§5.14. These are the sections most likely to be dropped for
/// being inconvenient, which is exactly why they are pinned.
#[test]
fn the_rfc_template_keeps_its_hard_sections() {
    let t = read("rfcs/0000-template.md");
    assert!(t.contains("Irreducibility analysis"), "core changes need the irreducibility test");
    assert!(t.contains("Entrenchment analysis"), "invariant 44 requires the entrenchment section");
    assert!(t.contains("Rejected alternatives"), "rejected alternatives must be recorded");
    assert!(t.contains("skip branch"), "every RFC must answer what happens when the checker cannot tell");
    assert!(t.contains("14 days"), "the comment period must be stated");
}

/// Until the launch decisions this test required every control that needed public hosting to stay MARKED
/// `PENDING-PUBLIC` — the natural drift is for a placeholder to quietly become a claim as launch approaches. Since
/// D-V2-154 each control is decided: LIVE, or not adopted with its reason, and CODEOWNERS names the maintainer's real
/// account. What must still never happen is a claim running ahead of its proof: no placeholder owner may remain, no row
/// may stay "pending a publication" that has happened, and SLSA L3 is a condition until it is verified.
#[test]
fn security_controls_are_decided_and_no_claim_runs_ahead_of_its_proof() {
    let s = read("SECURITY.md");
    assert!(
        !s.contains("PENDING-PUBLIC"),
        "a control may no longer wait for a publication that has been decided (D-V2-154): it is LIVE, or not adopted \
         with its reason — build-order D2"
    );
    assert!(
        s.contains("L3 is claimed only after"),
        "SLSA Build Level 3 stays a condition until `gh attestation verify --signer-workflow` has passed on a release"
    );
    let owners = read(".github/CODEOWNERS");
    assert!(!owners.contains("PENDING-PUBLIC"), "CODEOWNERS must name a real account, not a placeholder");
    let default_owner = owners.lines().find(|l| l.trim_start().starts_with("* ")).unwrap_or("");
    assert!(default_owner.contains("@jessesuniljs1-collab"), "the default owner is the maintainer's account: {default_owner}");
    for live in ["Release artifact signatures", "Reproducible builds", "SBOM", "Private vulnerability reporting"] {
        assert!(s.contains(live), "the controls table must list `{live}`");
    }
}

/// `.gitattributes` (ruling D19d) declares `* text=auto eol=lf`, on the stated evidence that every
/// tracked text file was already stored LF — "472/472 LF, zero CRLF". That was true when written.
///
/// **Nothing checked it afterwards, and it stopped being true.** By 2026-07-26 exactly one tracked
/// file was stored with CRLF in its committed blob: `docs/design/HARDENING_CAMPAIGN.md`, created
/// three days AFTER the attribute was adopted and rewritten by tooling on nearly every phase of the
/// campaign. It went unnoticed for the whole campaign because a `.gitattributes` line is a
/// declaration, not a gate, and the file's own §6 lists "a gate is blind to the failure it exists to
/// catch" as one of the two rules the campaign produced. Here there was no gate at all.
///
/// So this is the gate. It reads the INDEX — the bytes about to be committed — and not the working
/// tree: `eol=lf` normalizes on the way in, so a working copy may legitimately hold CRLF on a
/// machine with `core.autocrlf=true` while the repository stays clean. What must never contain a CR
/// is what gets stored. After a fresh checkout the index matches `HEAD`, so on CI this is exactly a
/// statement about the committed tree.
#[test]
fn no_tracked_text_file_is_stored_with_crlf() {
    // `-I` skips anything git considers binary, which is what keeps the signed release artifacts
    // (`*.dwx`, `*.sig`, pinned `-text` in .gitattributes) out of this — their bytes are a
    // signature's subject and nothing may normalize them.
    let out = std::process::Command::new("git")
        .current_dir(root())
        .args(["grep", "--files-with-matches", "--cached", "-I", "\r"])
        .output();
    let Ok(out) = out else {
        // A source tarball has no git. The invariant is about the repository, so there is nothing
        // to check here and nothing to fail — but say so rather than passing silently.
        eprintln!("note: `git` unavailable, line-ending invariant not checked");
        return;
    };
    let offenders: Vec<String> =
        String::from_utf8_lossy(&out.stdout).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    assert!(
        offenders.is_empty(),
        "`.gitattributes` declares `* text=auto eol=lf`, and these tracked files are stored with \
         CRLF in the committed blob: {offenders:#?}\n\nRenormalize them (`git add --renormalize \
         <path>`) — a declared invariant that only holds by luck is the shape ruling D19d meant to \
         end."
    );
}

/// **Every crate declares what it is, and only the CLI may be published.**
///
/// `STABILITY.md` §2 says plainly that *"the Rust crates are an implementation detail; the stable
/// interface is the language, the CLI, and the machine schemas."* That promise had no mechanism:
/// twelve of thirteen crates defaulted to publishable, at `version = "1.0.0"`, so a single
/// `cargo publish -p delulu-check` would have minted a semver contract over seventeen public
/// modules the stability document explicitly disclaims. `STABILITY.md`'s own §6 is a
/// promise-to-mechanism table; this test is the row that was missing.
///
/// The CLI is the exception because it is the only crate that could ever *be* a distributed
/// artifact — **not** because it is distributed. Nothing here is: there is no crates.io entry, and
/// the CLI's own path dependencies carry no version numbers, so `cargo publish` would refuse it
/// regardless. This gate prevents an accident; it does not preserve an install path that exists.
///
/// **`surface` and `publish` are deliberately two keys.** They answer different questions — *is this
/// part of the language product* versus *may this go to crates.io* — and the Survey's "shipped
/// crates" count rode on `publish` as a proxy for years because a single crate happened to answer
/// no to both. A count derived from a proxy is a measurement waiting to be wrong.
#[test]
fn every_crate_declares_its_surface_and_only_the_cli_publishes() {
    let crates_dir = root().join("crates");
    let mut checked = 0;
    let mut publishable: Vec<String> = Vec::new();
    let mut undeclared: Vec<String> = Vec::new();
    let mut language = 0;
    let mut tooling = 0;

    for entry in std::fs::read_dir(&crates_dir).expect("crates/ is readable").flatten() {
        let manifest = entry.path().join("Cargo.toml");
        if !manifest.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&manifest).expect("manifest is readable");
        checked += 1;

        let unpublishable = text.lines().any(|l| l.trim().starts_with("publish") && l.contains("false"));
        if !unpublishable && name != "delulu" {
            publishable.push(name.clone());
        }
        if unpublishable && name == "delulu" {
            panic!("the CLI must stay publishable: `cargo install delulu` is how anyone gets it");
        }

        match text.lines().find_map(|l| l.trim().strip_prefix("surface = ").map(|v| v.trim().trim_matches('"').to_string())) {
            Some(s) if s == "language" => language += 1,
            Some(s) if s == "tooling" => tooling += 1,
            Some(other) => panic!("{name} declares an unknown surface `{other}` — it is \"language\" or \"tooling\""),
            None => undeclared.push(name),
        }
    }

    assert!(checked >= 13, "the crate sweep found too few manifests to be right: {checked}");
    assert!(
        publishable.is_empty(),
        "these crates would be uploaded to crates.io at 1.0.0, minting a semver contract over \
         internals `STABILITY.md` §2 disclaims: {publishable:?}\n\
         Add `publish = false`. If a crate is genuinely meant to be a library other people depend \
         on, that is a change to the stability contract and needs a ruling, not a manifest edit."
    );
    assert!(
        undeclared.is_empty(),
        "these crates declare no `[package.metadata.delulu] surface`: {undeclared:?}\n\
         Every crate is either the language product or repository tooling, and the Survey's shipped \
         count is derived from the answer. Leaving it out is how that count came to ride on \
         `publish` instead."
    );
    assert!(language > 0 && tooling > 0, "both surfaces exist: {language} language, {tooling} tooling");
}

/// The two ignored advisories in `deny.toml` are ignored on **reachability** grounds, and this test
/// is what keeps that argument true instead of merely written down.
///
/// `cargo deny check advisories` reports "advisories ok", and that verdict is only worth anything
/// because two `ignore` entries carry a reason. Both say the vulnerable API is never called:
///
///   * RUSTSEC-2026-0176 — an out-of-bounds read in `nth`/`nth_back` on **PyList/PyTuple iterators**
///   * RUSTSEC-2026-0177 — a missing `Sync` bound on `PyCFunction::new_closure`
///
/// An ignore entry whose reason has quietly stopped being true is worse than no gate at all: the
/// tool prints a green line, and the green line is what people read.
///
/// **The entries originally justified themselves with a workspace-wide grep** — *"there is no
/// `.nth(` or `nth_back` anywhere in the workspace"* — and by 2026-08-07 there were sixteen, none of
/// them anywhere near Python. The criterion was a *proxy* for the real condition, and the proxy
/// drifted independently of the thing it stood for: a reviewer who ran it would get a false alarm,
/// and the second time they would stop believing it. This test checks the real condition instead,
/// which is scoped to the one file that touches pyo3 at all.
#[test]
fn the_ignored_pyo3_advisories_are_still_unreachable() {
    let deny = read("deny.toml");
    let python = read("crates/delulu-runtime/src/python.rs");

    // If the entries are gone (upgraded past them), there is nothing left to justify.
    let ignored_176 = deny.contains("RUSTSEC-2026-0176");
    let ignored_177 = deny.contains("RUSTSEC-2026-0177");
    if !ignored_176 && !ignored_177 {
        return;
    }

    // pyo3 appears in exactly one file. If that stops being true, every reachability argument
    // written about it is scoped to the wrong place and must be redone.
    // `use pyo3` / `pyo3::` — an actual dependency on the crate, not the word. The first version
    // matched any file CONTAINING "pyo3" and so flagged this very file, whose comments discuss it
    // at length. A scan that cannot tell a mention from a use will always find its own explanation.
    // Only `src/` is walked for the same reason: a test naming the crate is not a caller of it.
    let others: Vec<String> = walk_rust_sources()
        .into_iter()
        .filter(|(path, src)| {
            path.contains("/src/") && !path.ends_with("python.rs") && (src.contains("use pyo3") || src.contains("pyo3::"))
        })
        .map(|(p, _)| p)
        .collect();
    assert!(
        others.is_empty(),
        "pyo3 is now used outside `python.rs` ({others:?}), so the reachability reasons in \
         deny.toml — which only examined that one file — no longer cover the codebase"
    );

    if ignored_176 {
        assert!(
            !python.contains(".nth(") && !python.contains("nth_back"),
            "RUSTSEC-2026-0176 is ignored because this code never calls `nth`/`nth_back` on a \
             PyList/PyTuple iterator, and `python.rs` now contains one of them. Either the call is \
             on a Rust iterator (then narrow this test) or the advisory is now REACHABLE and the \
             ignore entry must go."
        );
    }
    if ignored_177 {
        assert!(
            !python.contains("PyCFunction") && !python.contains("new_closure"),
            "RUSTSEC-2026-0177 is ignored because `PyCFunction::new_closure` is never used, and \
             `python.rs` now names it. The ignore entry must go."
        );
    }
}

/// D-V2-260: no advisory is ignored. One that must be again gets its reason in `deny.toml`, its test here, and a change to this one.
#[test]
fn no_advisory_is_ignored() {
    let deny = read("deny.toml");
    let ignore: Vec<&str> = deny.lines().filter(|l| l.trim_start().starts_with("ignore")).collect();
    assert_eq!(ignore, ["ignore = []"], "deny.toml's ignore list");
    assert!(!deny.contains("{ id = \"RUSTSEC"), "an advisory is ignored");
}

/// D-V2-260: a tag of somebody else's repository can be moved to other code, a commit cannot. So every action is named by its
/// commit, every image by its digest, every `pip install` checks hashes, and a workflow starts with no right to write.
#[test]
fn what_ci_runs_is_pinned_and_may_only_read() {
    let dir = root().join(".github/workflows");
    let mut seen = 0;
    for f in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()) {
        let (name, text) = (f.display().to_string(), std::fs::read_to_string(&f).unwrap());
        for line in text.lines().map(|l| l.trim().trim_start_matches("- ")).filter(|l| !l.starts_with('#')) {
            if let Some(what) = line.strip_prefix("uses: ").filter(|w| !w.starts_with("./")) {
                let commit = what.split_whitespace().next().unwrap().split_once('@').map_or("", |(_, c)| c);
                assert!(commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit()), "{name}: `{line}` names no commit");
                seen += 1;
            }
            // A cache is written by every run and read by a tag's: a way into a release for what is not in its commit.
            assert!(!name.contains("release") || !line.contains("cache"), "{name}: `{line}` puts a cache in a release");
            assert!(!line.contains("pip install") || line.contains("--require-hashes"), "{name}: `{line}` checks no hash");
        }
        let top = text.lines().skip_while(|l| !l.starts_with("permissions:")).skip(1).take_while(|l| l.starts_with(' '));
        let top: Vec<&str> = top.map(str::trim).collect();
        assert_eq!(top, ["contents: read"], "{name}: the rights every job starts with");
    }
    assert!(seen > 60, "only {seen} actions read");
    for line in read("Dockerfile").lines().filter(|l| l.starts_with("FROM ")) {
        assert!(line.contains("@sha256:"), "Dockerfile: `{line}` names no digest");
    }
}

/// Every first-party `.rs` file, as (repo-relative path, contents).
fn walk_rust_sources() -> Vec<(String, String)> {
    let root = root();
    let mut out = Vec::new();
    let mut stack = vec![root.join("crates")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            // `.claude` holds a second copy of the repository at an old commit; walking it would
            // report findings about code that is not this checkout.
            if p.is_dir() {
                let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
                if name != "target" && name != ".claude" {
                    stack.push(p);
                }
            } else if p.extension().is_some_and(|x| x == "rs") {
                if let Ok(src) = std::fs::read_to_string(&p) {
                    let rel = p.strip_prefix(&root).unwrap_or(&p).to_string_lossy().to_string();
                    out.push((rel.replace('\\', "/"), src));
                }
            }
        }
    }
    out
}
