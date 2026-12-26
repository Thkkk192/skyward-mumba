use skyward_programs::loaded::{self, Beyond};
use std::path::{Path, PathBuf};

fn linked(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/loaded")
        .join(name)
}

fn put(folder: &Path, name: &str) {
    std::fs::create_dir_all(folder).unwrap();
    std::fs::copy(linked(name), folder.join(name)).unwrap();
}

struct Laid {
    program: PathBuf,
    own: PathBuf,
    system: PathBuf,
    bootstrap: PathBuf,
}

fn laid(root: &Path) -> Laid {
    let laid = Laid {
        program: root.join("odm/bin/hw/program"),
        own: root.join("system/lib64"),
        system: root.join("mnt/system/system/lib64"),
        bootstrap: root.join("mnt/system/system/lib64/bootstrap"),
    };
    put(laid.program.parent().unwrap(), "program");
    put(&laid.own, "libown.so");
    put(&laid.own.join("more"), "libmore.so");
    put(&laid.system, "libdeep.so");
    put(&laid.system, "libshared.so");
    put(&laid.bootstrap, "libbootstrap.so");
    std::os::unix::fs::symlink(
        "/apex/com.android.runtime/lib64/bionic/libbootstrap.so",
        laid.system.join("libbootstrap.so"),
    )
    .unwrap();
    laid
}

#[test]
fn what_the_loader_finds_in_none_of_its_folders_is_found_in_the_others() {
    let root = tempfile::tempdir().unwrap();
    let laid = laid(root.path());
    put(&laid.own.join("extra/lib64"), "libextra.so");
    let loader = [
        laid.own.clone(),
        root.path().join("odm/lib64"),
        root.path().join("vendor/lib64"),
    ];
    let others = [
        laid.own.clone(),
        laid.system.clone(),
        laid.bootstrap.clone(),
    ];
    let found = loaded::beyond(&laid.program, &loader, &others, &laid.own).unwrap();
    let expected = Beyond {
        elsewhere: vec![
            laid.system.join("libshared.so"),
            laid.system.join("libdeep.so"),
            laid.bootstrap.join("libbootstrap.so"),
        ],
        nowhere: vec!["libgone.so".into()],
    };
    assert_eq!(found, expected);
}

#[test]
fn what_is_put_in_the_loader_s_folder_is_found_there() {
    let root = tempfile::tempdir().unwrap();
    let laid = laid(root.path());
    put(&laid.own.join("extra/lib64"), "libextra.so");
    let loader = [laid.own.clone()];
    let others = [laid.system.clone(), laid.bootstrap.clone()];
    for file in loaded::beyond(&laid.program, &loader, &others, &laid.own)
        .unwrap()
        .elsewhere
    {
        std::fs::copy(&file, laid.own.join(file.file_name().unwrap())).unwrap();
    }
    assert_eq!(
        loaded::beyond(&laid.program, &loader, &others, &laid.own).unwrap(),
        Beyond {
            elsewhere: Vec::new(),
            nowhere: vec!["libgone.so".into()]
        }
    );
}

#[test]
fn a_library_found_elsewhere_names_its_folders_from_where_it_is_put() {
    let root = tempfile::tempdir().unwrap();
    let laid = laid(root.path());
    put(&laid.system.join("extra/lib64"), "libextra.so");
    let found = loaded::beyond(
        &laid.program,
        std::slice::from_ref(&laid.own),
        &[laid.system.clone(), laid.bootstrap.clone()],
        &laid.own,
    )
    .unwrap();
    assert_eq!(found.nowhere, ["libgone.so", "libextra.so"]);
}

#[test]
fn a_file_that_is_no_program_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("program");
    std::fs::write(&file, "#!/system/bin/sh\n").unwrap();
    let refused = loaded::beyond(&file, &[], &[], root.path()).unwrap_err();
    assert!(
        format!("{refused:#}").contains(&file.display().to_string()),
        "{refused:#}"
    );
}
