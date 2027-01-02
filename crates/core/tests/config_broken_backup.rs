use smooth_core::config::Config;
use std::fs;
#[test]
fn repeated_malformed_revisions_keep_original_backup(){
 let dir=std::env::temp_dir().join(format!("stillbar-broken-config-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
 fs::create_dir(&dir).unwrap();let path=dir.join("config.toml");
 let a="[look\ntint=0.5";let b="[general\nsize=bad";
 fs::write(&path,a).unwrap();assert_eq!(Config::load(&path),Config::default());
 let first=path.with_extension("broken.toml");
 fs::write(&path,b).unwrap();assert_eq!(Config::load(&path),Config::default());
 let previous=fs::read_to_string(&first).unwrap();let next=fs::read_to_string(path.with_extension("broken.1.toml"));
 let _=Config::load(&path);
 let newest=fs::read_to_string(&path).unwrap();
 let extra=path.with_extension("broken.2.toml").exists();
 for entry in fs::read_dir(&dir).unwrap(){let entry=entry.unwrap();fs::remove_file(entry.path()).unwrap();}
 fs::remove_dir(&dir).unwrap();
 assert_eq!(previous,a);assert_eq!(next.unwrap(),b);assert_eq!(newest,b);assert!(!extra);
}
