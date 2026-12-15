//! `ptc import` -- LIFECYCLE.md stage 2. Copies raw records (a file or a
//! whole directory tree) into `data/<collection>/`, registers the
//! collection in `capsule.yaml` if it isn't already declared, and appends
//! an `import` event -- including the batch's actual destination `path`,
//! not just its free-text `source` description -- to
//! `data/provenance/events.yaml` (METADATA.md, ROADMAP.md item 10).
//!
//! ROADMAP.md item 22.

use crate::model::{self, LifecycleStage};
use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// Extensions (lowercase, no dot) that mean "this is a proprietary email
/// container" -- Outlook's PST/OLM exports, or an individual Outlook MSG
/// file -- as opposed to an open format like mbox or `.eml`. See
/// FORMAT.md's "Email format" note: Principle #3 (no proprietary
/// lock-in) applies to email the same as anything else, but unlike
/// photos/video, email's *default* export format often isn't open.
const PROPRIETARY_EMAIL_EXTENSIONS: &[&str] = &["pst", "olm", "msg"];

pub struct ImportSummary {
    pub files_copied: usize,
    pub bytes_copied: u64,
    pub collection: String,
    pub collection_path: String,
    pub collection_registered: bool,
    /// Destination-relative paths of any imported file whose extension
    /// matches `PROPRIETARY_EMAIL_EXTENSIONS` -- a warning, not a reason
    /// to refuse the import; nothing is frozen until sealing.
    pub proprietary_email_files: Vec<String>,
}

pub fn import(
    root: &Path,
    source: &Path,
    collection: &str,
    source_description: Option<&str>,
    agent: Option<&str>,
) -> Result<ImportSummary> {
    if collection.is_empty()
        || collection.contains(['/', '\\'])
        || collection.chars().any(|c| c.is_control() || "\"'#:".contains(c))
    {
        bail!(
            "--collection must be a plain name -- not a path, and without control characters \
             or the characters \"'#: (got {collection:?})"
        );
    }
    if !source.exists() {
        bail!("import source {} does not exist", source.display());
    }

    let capsule_yaml_path = root.join("capsule.yaml");
    let capsule = model::read_capsule_yaml(&capsule_yaml_path).with_context(|| {
        format!(
            "{} must exist and parse before importing",
            capsule_yaml_path.display()
        )
    })?;

    model::ensure_pre_seal_stage(capsule.status.lifecycle_stage)?;

    let existing = capsule
        .collections
        .as_ref()
        .and_then(|cs| cs.iter().find(|c| c.name == collection));
    let collection_registered = existing.is_none();
    let collection_rel_path = match existing {
        Some(c) => c.path.clone(),
        None => format!("data/{collection}"),
    };
    let collection_dir = root.join(&collection_rel_path);

    guard_against_self_copy(source, &collection_dir)?;

    let (files_copied, bytes_copied, proprietary_email_paths) =
        copy_into_collection(source, &collection_dir)?;
    let proprietary_email_files = proprietary_email_paths
        .iter()
        .map(|p| {
            p.strip_prefix(root)
                .unwrap_or(p)
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();

    if collection_registered {
        model::patch_add_collection(&capsule_yaml_path, collection, &collection_rel_path)?;
    }

    if capsule.status.lifecycle_stage == LifecycleStage::Origination {
        model::patch_lifecycle_stage(&capsule_yaml_path, "import")?;
    }

    let destination_rel = destination_root(source, &collection_dir)?
        .strip_prefix(root)
        .with_context(|| format!("computing a path relative to {}", root.display()))?
        .to_string_lossy()
        .replace('\\', "/");

    let agent = agent
        .map(str::to_string)
        .unwrap_or_else(|| format!("ptc CLI v{}", env!("CARGO_PKG_VERSION")));
    let source_description = source_description
        .map(str::to_string)
        .unwrap_or_else(|| format!("Copied from {}", source.display()));
    model::append_event(
        root,
        model::EventLog::Provenance,
        &model::EventFields {
            event_type: "import",
            agent: &agent,
            collection: Some(collection),
            path: Some(&destination_rel),
            source: Some(&source_description),
            outcome: None,
            note: None,
        },
    )?;

    Ok(ImportSummary {
        files_copied,
        bytes_copied,
        collection: collection.to_string(),
        collection_path: collection_rel_path,
        collection_registered,
        proprietary_email_files,
    })
}

fn guard_against_self_copy(source: &Path, collection_dir: &Path) -> Result<()> {
    let source_abs =
        fs::canonicalize(source).with_context(|| format!("resolving {}", source.display()))?;
    let dest_abs = resolve_as_far_as_possible(collection_dir)?;
    if dest_abs == source_abs || dest_abs.starts_with(&source_abs) {
        bail!(
            "import destination {} is inside (or is) the import source {} -- refusing to copy a directory into itself",
            collection_dir.display(),
            source.display()
        );
    }
    Ok(())
}

/// Resolve `path` the same way `fs::canonicalize` would, except it
/// tolerates `path` (or any of its trailing components) not existing
/// yet -- the common case for a brand-new collection's directory, which
/// `copy_into_collection` only creates *after* this guard runs. Walks up
/// to the nearest existing ancestor, canonicalizes that, then rejoins the
/// not-yet-existing tail components literally. Safe here specifically
/// because the only caller's tail is always `data/<collection>`, and
/// `<collection>` is already validated (by `import`) to contain no `/`
/// or `\` -- so there's no `..` for an uncanonicalized rejoin to hide.
fn resolve_as_far_as_possible(path: &Path) -> Result<PathBuf> {
    let mut tail = Vec::new();
    let mut existing = path;
    while !existing.exists() {
        tail.push(
            existing
                .file_name()
                .with_context(|| format!("{} has no file/directory name", path.display()))?,
        );
        existing = existing
            .parent()
            .with_context(|| format!("no existing ancestor found for {}", path.display()))?;
    }
    let mut resolved =
        fs::canonicalize(existing).with_context(|| format!("resolving {}", existing.display()))?;
    for component in tail.into_iter().rev() {
        resolved.push(component);
    }
    Ok(resolved)
}

/// Copy `source` (a file or a directory tree) into `collection_dir` -- see
/// `plan_copy` for how a directory's own name is preserved as a subfolder.
/// Refuses (without copying anything) if any destination file already
/// exists, rather than silently overwriting or leaving a half-finished
/// copy behind.
fn copy_into_collection(source: &Path, collection_dir: &Path) -> Result<(usize, u64, Vec<PathBuf>)> {
    let pairs = plan_copy(source, collection_dir)?;

    let conflicts: Vec<&PathBuf> = pairs
        .iter()
        .map(|(_, dest)| dest)
        .filter(|dest| dest.exists())
        .collect();
    if !conflicts.is_empty() {
        let list = conflicts
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n  ");
        bail!("refusing to overwrite existing file(s):\n  {list}");
    }

    let mut files_copied = 0usize;
    let mut bytes_copied = 0u64;
    let mut proprietary_email_files = Vec::new();
    for (src, dest) in &pairs {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        }
        bytes_copied += fs::copy(src, dest)
            .with_context(|| format!("copying {} to {}", src.display(), dest.display()))?;
        preserve_mtime(src, dest)?;
        files_copied += 1;
        if is_proprietary_email_format(src) {
            proprietary_email_files.push(dest.clone());
        }
    }

    Ok((files_copied, bytes_copied, proprietary_email_files))
}

/// Whether `path`'s extension matches a known proprietary email
/// container (case-insensitive) -- independent of which collection it's
/// being imported into, since collection names are creator-defined
/// (FORMAT.md) and not a reliable signal that a file is actually email.
fn is_proprietary_email_format(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            PROPRIETARY_EMAIL_EXTENSIONS
                .iter()
                .any(|known| known.eq_ignore_ascii_case(ext))
        })
}

/// `fs::copy` alone copies bytes and permissions only -- it does not carry
/// over the source's modified time, which scholars often rely on as their
/// only clue to when a record was actually made (Phase 5 outreach
/// feedback, Dr. Alex Poole: "scholars often rely on those dates as the
/// only clues as to when something was made"). Set it explicitly after
/// every copy rather than silently losing it.
fn preserve_mtime(src: &Path, dest: &Path) -> Result<()> {
    let mtime = fs::metadata(src)
        .with_context(|| format!("reading metadata for {}", src.display()))?
        .modified()
        .with_context(|| format!("{} has no modified time available", src.display()))?;
    fs::File::options()
        .write(true)
        .open(dest)
        .with_context(|| format!("opening {} to set its modified time", dest.display()))?
        .set_modified(mtime)
        .with_context(|| format!("setting modified time on {}", dest.display()))
}

/// Where a source lands under a collection: a single file goes directly
/// under `collection_dir`, while a directory is nested under its own name
/// (`data/photos/1945/`, not flattened straight into `data/photos/`) --
/// otherwise re-importing several same-named-file source directories into
/// one collection (e.g. a "1945" and a "1946" photo folder both going into
/// "photos") would silently collide or lose which folder a file came from.
/// Shared by `plan_copy` (to know where to write) and `import` (to record
/// where a batch landed in the provenance event).
fn destination_root(source: &Path, collection_dir: &Path) -> Result<PathBuf> {
    let name = source
        .file_name()
        .with_context(|| format!("{} has no file/directory name", source.display()))?;
    Ok(collection_dir.join(name))
}

fn plan_copy(source: &Path, collection_dir: &Path) -> Result<Vec<(PathBuf, PathBuf)>> {
    let dest_root = destination_root(source, collection_dir)?;

    if source.is_file() {
        return Ok(vec![(source.to_path_buf(), dest_root)]);
    }

    let mut pairs = Vec::new();
    for entry in WalkDir::new(source) {
        let entry = entry.with_context(|| format!("walking {}", source.display()))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(source)
            .with_context(|| format!("computing a path relative to {}", source.display()))?;
        pairs.push((entry.path().to_path_buf(), dest_root.join(rel)));
    }
    Ok(pairs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        Access, Capsule, CapsuleIdentity, Integrity, ManifestAlgorithm, PrivacyZone, ReleasePolicy,
        ReleasePolicyType, Status, SPEC_VERSION,
    };

    fn write_test_capsule(root: &Path, stage: LifecycleStage) {
        let capsule = Capsule {
            capsule: CapsuleIdentity {
                spec_version: SPEC_VERSION.to_string(),
                id: "urn:uuid:00000000-0000-0000-0000-000000000000".to_string(),
                created: "2026-08-30".to_string(),
                creator: None,
            },
            purpose: None,
            series: None,
            collections: None,
            access: Access {
                default_privacy_zone: PrivacyZone::Restricted,
                default_release_policy: ReleasePolicy {
                    policy_type: ReleasePolicyType::Immediate,
                    date: None,
                    years: None,
                    description: None,
                },
            },
            custody: None,
            encryption: None,
            integrity: Integrity {
                manifest_algorithm: ManifestAlgorithm::Sha256,
            },
            status: Status {
                lifecycle_stage: stage,
            },
        };
        model::write_capsule_yaml(&root.join("capsule.yaml"), &capsule, "").unwrap();
    }

    #[test]
    fn refuses_a_self_copy_into_a_brand_new_collection() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_test_capsule(root, LifecycleStage::Origination);

        // "newcol" has never been imported into before, so
        // data/newcol/ doesn't exist on disk yet -- exactly the case
        // that let the self-copy guard silently no-op, since
        // fs::canonicalize on a non-existent path used to just fail and
        // get swallowed.
        match import(root, root, "newcol", None, None) {
            Ok(_) => panic!("expected a self-copy error, import succeeded instead"),
            Err(err) => assert!(
                err.to_string().contains("refusing to copy a directory into itself"),
                "unexpected error: {err}"
            ),
        }
        assert!(!root.join("data").join("newcol").exists());
    }

    #[test]
    fn refuses_a_collection_name_with_yaml_special_characters() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_test_capsule(root, LifecycleStage::Origination);

        let source_file = dir.path().join("photo.jpg");
        fs::write(&source_file, b"x").unwrap();

        for bad in ["x: y", "x\"y", "x'y", "x#y", "x\ny"] {
            match import(root, &source_file, bad, None, None) {
                Ok(_) => panic!("expected {bad:?} to be refused as a collection name"),
                Err(err) => assert!(
                    err.to_string().contains("--collection must be a plain name"),
                    "unexpected error for {bad:?}: {err}"
                ),
            }
        }
    }

    #[test]
    fn imports_a_single_file_and_registers_collection() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_test_capsule(root, LifecycleStage::Origination);

        let source_dir = dir.path().join("source");
        fs::create_dir_all(&source_dir).unwrap();
        let source_file = source_dir.join("photo.jpg");
        fs::write(&source_file, b"fake image bytes").unwrap();

        let summary = import(root, &source_file, "photos", None, None).unwrap();
        assert_eq!(summary.files_copied, 1);
        assert_eq!(summary.bytes_copied, 16);
        assert!(summary.collection_registered);

        let copied = root.join("data").join("photos").join("photo.jpg");
        assert!(copied.exists());

        let capsule_text = fs::read_to_string(root.join("capsule.yaml")).unwrap();
        assert!(capsule_text.contains("- name: \"photos\""));
        assert!(capsule_text.contains("path: \"data/photos\""));
        assert!(capsule_text.contains("lifecycle_stage: import"));

        let events_text =
            fs::read_to_string(root.join("data").join("provenance").join("events.yaml")).unwrap();
        assert!(events_text.contains("type: import"));
        assert!(events_text.contains("collection: \"photos\""));
        assert!(events_text.contains(r#"path: "data/photos/photo.jpg""#));
    }

    #[test]
    fn warns_on_proprietary_email_container_formats() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_test_capsule(root, LifecycleStage::Origination);

        let source_dir = dir.path().join("source");
        fs::create_dir_all(&source_dir).unwrap();
        let outlook_export = source_dir.join("inbox.pst");
        fs::write(&outlook_export, b"fake pst bytes").unwrap();

        // Collection name doesn't matter -- the check is file-extension
        // based, since collection names are creator-defined (FORMAT.md),
        // not a fixed "this one is email" taxonomy.
        let summary = import(root, &outlook_export, "correspondence", None, None).unwrap();
        assert_eq!(summary.proprietary_email_files.len(), 1);
        assert_eq!(
            summary.proprietary_email_files[0],
            "data/correspondence/inbox.pst"
        );
    }

    #[test]
    fn does_not_warn_on_open_email_formats() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_test_capsule(root, LifecycleStage::Origination);

        let source_dir = dir.path().join("source");
        fs::create_dir_all(&source_dir).unwrap();
        let eml_file = source_dir.join("2020-taxes.eml");
        fs::write(&eml_file, b"From: a@example.com").unwrap();

        let summary = import(root, &eml_file, "email", None, None).unwrap();
        assert!(summary.proprietary_email_files.is_empty());
    }

    #[test]
    fn preserves_the_source_files_original_modified_time() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_test_capsule(root, LifecycleStage::Origination);

        let source_dir = dir.path().join("source");
        fs::create_dir_all(&source_dir).unwrap();
        let source_file = source_dir.join("old.txt");
        fs::write(&source_file, b"old content").unwrap();

        // An arbitrary, clearly-not-"now" time (2015-03-18), in whole
        // seconds to avoid filesystem sub-second-precision truncation
        // making an exact comparison flaky.
        let original_mtime =
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_426_636_800);
        fs::File::options()
            .write(true)
            .open(&source_file)
            .unwrap()
            .set_modified(original_mtime)
            .unwrap();

        import(root, &source_file, "writing", None, None).unwrap();

        let copied = root.join("data").join("writing").join("old.txt");
        let copied_mtime = fs::metadata(&copied).unwrap().modified().unwrap();
        assert_eq!(
            copied_mtime, original_mtime,
            "ptc import must preserve a file's original modified time, not stamp it with the copy time -- scholars rely on this date"
        );
    }

    #[test]
    fn imports_a_directory_tree_preserving_structure() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_test_capsule(root, LifecycleStage::Origination);

        let source_dir = dir.path().join("export");
        fs::create_dir_all(source_dir.join("2020")).unwrap();
        fs::write(source_dir.join("2020").join("a.txt"), b"a").unwrap();
        fs::write(source_dir.join("b.txt"), b"bb").unwrap();

        let summary = import(root, &source_dir, "writing", None, None).unwrap();
        assert_eq!(summary.files_copied, 2);
        assert_eq!(summary.bytes_copied, 3);

        // The source directory's own name ("export") is preserved as a
        // subfolder, so re-importing a same-named-file "2021" folder later
        // wouldn't collide with this one.
        assert!(root
            .join("data")
            .join("writing")
            .join("export")
            .join("2020")
            .join("a.txt")
            .exists());
        assert!(root
            .join("data")
            .join("writing")
            .join("export")
            .join("b.txt")
            .exists());
    }

    #[test]
    fn imports_multiple_source_directories_into_one_collection_without_colliding() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_test_capsule(root, LifecycleStage::Origination);

        let dir_1945 = dir.path().join("1945");
        fs::create_dir_all(&dir_1945).unwrap();
        fs::write(dir_1945.join("img0001.jpg"), b"a").unwrap();

        let dir_1946 = dir.path().join("1946");
        fs::create_dir_all(&dir_1946).unwrap();
        fs::write(dir_1946.join("img0001.jpg"), b"bb").unwrap();

        import(root, &dir_1945, "photos", None, None).unwrap();
        import(root, &dir_1946, "photos", None, None).unwrap();

        assert!(root
            .join("data")
            .join("photos")
            .join("1945")
            .join("img0001.jpg")
            .exists());
        assert!(root
            .join("data")
            .join("photos")
            .join("1946")
            .join("img0001.jpg")
            .exists());

        // Each batch's provenance event records exactly where it landed,
        // so the two years stay distinguishable in the log even though
        // both share the "photos" collection.
        let events_text =
            fs::read_to_string(root.join("data").join("provenance").join("events.yaml")).unwrap();
        assert!(events_text.contains(r#"path: "data/photos/1945""#));
        assert!(events_text.contains(r#"path: "data/photos/1946""#));
    }

    #[test]
    fn refuses_to_overwrite_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_test_capsule(root, LifecycleStage::Origination);

        let source_dir = dir.path().join("source");
        fs::create_dir_all(&source_dir).unwrap();
        fs::write(source_dir.join("photo.jpg"), b"new content").unwrap();

        // Pre-existing file at the path this import will actually land on
        // -- nested under the source directory's own name.
        let conflicting = root
            .join("data")
            .join("photos")
            .join("source")
            .join("photo.jpg");
        fs::create_dir_all(conflicting.parent().unwrap()).unwrap();
        fs::write(&conflicting, b"already here").unwrap();

        let result = import(root, &source_dir, "photos", None, None);
        assert!(result.is_err());
        // Original content must be untouched.
        assert_eq!(fs::read(&conflicting).unwrap(), b"already here");
    }

    #[test]
    fn refuses_to_import_after_sealing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_test_capsule(root, LifecycleStage::Sealing);

        let source_file = dir.path().join("f.txt");
        fs::write(&source_file, b"x").unwrap();

        let result = import(root, &source_file, "writing", None, None);
        assert!(result.is_err());
        assert!(!root.join("data").join("writing").exists());
    }

    #[test]
    fn does_not_reregister_an_already_declared_collection() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let capsule_path = root.join("capsule.yaml");
        write_test_capsule(root, LifecycleStage::Import);
        // Hand-append a pre-existing "photos" collection with a
        // non-default path, and a comment, to prove both the "already
        // registered" check and comment-preservation.
        let mut text = fs::read_to_string(&capsule_path).unwrap();
        text = text.replace(
            "access:",
            "collections:\n  # a hand-written comment\n  - name: photos\n    path: data/photos\naccess:",
        );
        fs::write(&capsule_path, &text).unwrap();

        let source_file = dir.path().join("photo.jpg");
        fs::write(&source_file, b"x").unwrap();

        let summary = import(root, &source_file, "photos", None, None).unwrap();
        assert!(!summary.collection_registered);

        let capsule_text = fs::read_to_string(&capsule_path).unwrap();
        // Still the original hand-written (unquoted) line -- the
        // collection was already declared, so patch_add_collection never
        // ran and nothing was rewritten.
        assert_eq!(capsule_text.matches("- name: photos").count(), 1);
        assert!(capsule_text.contains("# a hand-written comment"));
    }
}
