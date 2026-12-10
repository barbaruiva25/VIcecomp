//! Testa a aplicação de um pacote de atualização do LARP:
//! prefixo `Larp/`, preservação de dados do usuário e marcador de versão.

use std::fs;
use std::io::Write;
use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "nvidia_vice_test_{name}_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_zip(path: &std::path::Path, entries: &[(&str, &str)]) {
    let file = fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::FileOptions::default()
        .compression_method(zip::CompressionMethod::Stored);
    for (name, content) in entries {
        zip.start_file(*name, opts).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn apply_update_strips_larp_prefix_and_preserves_user_data() {
    let root = temp_dir("apply");
    let larp = root.join("Larp");
    fs::create_dir_all(larp.join("data").join("saves")).unwrap();
    fs::create_dir_all(larp.join("cache")).unwrap();
    fs::create_dir_all(larp.join("logs")).unwrap();
    fs::write(larp.join("data").join("saves").join("slot1.sav"), b"save antigo").unwrap();
    fs::write(larp.join("cache").join("cache.bin"), b"cache").unwrap();
    fs::write(larp.join("controls.ini"), b"controles do usuario").unwrap();
    fs::write(larp.join("options.ini"), b"options do usuario").unwrap();
    fs::write(larp.join("game-dir.txt"), b"G:\\GTA VI").unwrap();

    let zip_path = root.join("update.zip");
    write_zip(
        &zip_path,
        &[
            ("Larp/", ""),
            ("Larp/bin/", ""),
            ("Larp/bin/larp.exe", "NOVO LARP"),
            ("Larp/BUILD.txt", "LarpCity v9.9.9 - Windows NVIDIA (FULL)"),
            ("Larp/data/saves/novo.sav", "nao deve entrar"),
            ("Larp/controls.ini", "nao deve sobrescrever"),
            ("Larp/options.ini", "nao deve sobrescrever"),
            ("Larp/game-dir.txt", "nao deve sobrescrever"),
        ],
    );

    let applied = nvidia_vice_core::updater::apply_update(&zip_path, &larp).unwrap();
    assert_eq!(applied, 2, "apenas larp.exe e BUILD.txt devem ser gravados");

    assert_eq!(
        fs::read_to_string(larp.join("bin").join("larp.exe")).unwrap(),
        "NOVO LARP"
    );
    // O prefixo Larp/ foi removido: nada foi criado em Larp/Larp.
    assert!(!larp.join("Larp").exists());
    // Dados do usuário intactos.
    assert_eq!(
        fs::read_to_string(larp.join("data").join("saves").join("slot1.sav")).unwrap(),
        "save antigo"
    );
    assert!(!larp.join("data").join("saves").join("novo.sav").exists());
    assert_eq!(
        fs::read_to_string(larp.join("controls.ini")).unwrap(),
        "controles do usuario"
    );
    assert_eq!(
        fs::read_to_string(larp.join("options.ini")).unwrap(),
        "options do usuario"
    );
    assert_eq!(
        fs::read_to_string(larp.join("game-dir.txt")).unwrap(),
        "G:\\GTA VI"
    );
    assert_eq!(
        nvidia_vice_core::updater::installed_version(&larp).unwrap(),
        "9.9.9"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn apply_update_without_prefix_keeps_bin_folder() {
    // Alguns pacotes UPDATE trazem caminhos relativos (bin/...), sem Larp/.
    let root = temp_dir("noprefix");
    let larp = root.join("Larp");
    fs::create_dir_all(&larp).unwrap();
    let zip_path = root.join("update.zip");
    write_zip(&zip_path, &[("bin/larp.exe", "EXE DIRETO")]);

    let applied = nvidia_vice_core::updater::apply_update(&zip_path, &larp).unwrap();
    assert_eq!(applied, 1);
    assert_eq!(
        fs::read_to_string(larp.join("bin").join("larp.exe")).unwrap(),
        "EXE DIRETO"
    );
    assert!(!larp.join("larp.exe").exists());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn version_txt_marker_wins_over_old_build_txt() {
    let root = temp_dir("version");
    fs::write(root.join("BUILD.txt"), "LarpCity v1.2.6-rc.1 - Windows NVIDIA (FULL)").unwrap();
    assert_eq!(
        nvidia_vice_core::updater::installed_version(&root).unwrap(),
        "1.2.6-rc.1"
    );
    fs::write(root.join("version.txt"), "1.3.1-rc.3-test1").unwrap();
    assert_eq!(
        nvidia_vice_core::updater::installed_version(&root).unwrap(),
        "1.3.1-rc.3-test1"
    );
    let _ = fs::remove_dir_all(&root);
}
