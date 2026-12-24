use std::fs;
use std::path::PathBuf;

use super::*;

/// A small project in the temp folder. All tests of a run share the parsers, which come from the network once.
struct Project {
    base: PathBuf,
    root: PathBuf,
}

impl Project {
    fn new(name: &str, files: &[(&str, &str)]) -> Project {
        let base = std::env::temp_dir().join(format!("wisply-refactor-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("app");
        for (path, text) in files {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Project { base, root }
    }

    fn ask<'a>(&'a self, name: &'a str) -> Ask<'a> {
        Ask { home: &self.base, root: &self.root, name, file: None, yes: false }
    }

    fn rename(&self, name: &str, to: &str) -> Result<String, No> {
        rename(&self.ask(name), &Rename { to, all: false, also: &[], dry: false })
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.root.join(file)).unwrap_or_default()
    }

    /// The lines of a file that are not as they were: what is there now, without the space around it.
    fn changed(&self, file: &str, before: &str) -> Vec<String> {
        let now = self.read(file);
        assert_eq!(now.lines().count(), before.lines().count(), "{now}");
        now.lines().zip(before.lines()).filter(|(a, b)| a != b).map(|(a, _)| a.trim().to_string()).collect()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

const STORE_RS: &str = r#"/// Loads one file.
pub fn load(path: &str) -> String {
    path.to_string()
}

#[derive(Default)]
pub struct Store {
    pub path: String,
}

impl Store {
    /// Loads its file.
    pub fn load(&self) -> String {
        load(&self.path)
    }

    pub fn twice(&self) -> String {
        self.load() + &self.load()
    }
}
"#;

const MAIN_RS: &str = r#"mod store;
use store::{Store, load};

fn main() {
    // load comes from the store.
    let one = load("a");
    let store = Store::default();
    println!("{one} {}", store.load());
    println!("{}", store::load("b"));
    other();
}

fn other() {
    let load = 3;
    println!("load {load}");
}

fn unknown(all: Vec<Store>) {
    all.iter().for_each(|s| drop(s.load()));
}
"#;

#[test]
fn a_function_and_a_method_of_one_name_are_told_apart() {
    let p = Project::new("rust", &[("src/store.rs", STORE_RS), ("src/main.rs", MAIN_RS)]);
    let no = p.rename("load", "fetch").unwrap_err();
    assert!(no.what.starts_with("2 different things have the name load:"), "{no:?}");
    assert!(no.what.contains("src/store.rs:2 function load") && no.what.contains("src/store.rs:13 method Store.load"));

    let said = p.rename("store.load", "fetch").unwrap();
    assert_eq!(p.changed("src/store.rs", STORE_RS), ["pub fn fetch(path: &str) -> String {", "fetch(&self.path)"]);
    let want = ["use store::{Store, fetch};", "let one = fetch(\"a\");", "println!(\"{}\", store::fetch(\"b\"));"];
    assert_eq!(p.changed("src/main.rs", MAIN_RS), want);
    assert!(said.starts_with("renamed store.load to fetch: 5 places in 2 files\n"), "{said}");
    assert!(said.contains("src/main.rs:5  // load comes from the store."), "{said}");

    assert!(undo(&p.base, &p.root).unwrap().starts_with("taken back: rename store.load to fetch (2 files"));
    assert_eq!((p.read("src/store.rs"), p.read("src/main.rs")), (STORE_RS.to_string(), MAIN_RS.to_string()));
    assert!(undo(&p.base, &p.root).is_err());

    let said = p.rename("Store.load", "read").unwrap();
    let want = ["pub fn read(&self) -> String {", "self.read() + &self.read()"];
    assert_eq!(p.changed("src/store.rs", STORE_RS), want);
    assert_eq!(p.changed("src/main.rs", MAIN_RS), ["println!(\"{one} {}\", store.read());"]);
    assert!(said.contains("not sure, not changed (change them with --also src/main.rs:19):"), "{said}");
    let also = ["src/main.rs:19".to_string()];
    rename(&p.ask("Store.load"), &Rename { to: "read", all: false, also: &also, dry: false }).unwrap();
    assert!(p.read("src/main.rs").contains("drop(s.read())"));
}

#[test]
fn a_variable_a_field_and_a_type_get_new_names() {
    let p = Project::new("names", &[("src/store.rs", STORE_RS), ("src/main.rs", MAIN_RS)]);
    p.rename("other.load", "count").unwrap();
    assert_eq!(p.changed("src/main.rs", MAIN_RS), ["let count = 3;", "println!(\"load {count}\");"]);
    undo(&p.base, &p.root).unwrap();

    p.rename("Store.path", "file").unwrap();
    assert_eq!(p.changed("src/store.rs", STORE_RS), ["pub file: String,", "load(&self.file)"]);
    undo(&p.base, &p.root).unwrap();

    p.rename("Store", "Shelf").unwrap();
    let want = ["use store::{Shelf, load};", "let store = Shelf::default();", "fn unknown(all: Vec<Shelf>) {"];
    assert_eq!(p.changed("src/main.rs", MAIN_RS), want);
    assert_eq!(p.changed("src/store.rs", STORE_RS), ["pub struct Shelf {", "impl Shelf {"]);
}

#[test]
fn a_rename_that_would_mix_things_up_changes_nothing() {
    let p = Project::new("clash", &[("src/store.rs", STORE_RS), ("src/main.rs", MAIN_RS)]);
    let untouched = || assert_eq!((p.read("src/store.rs"), p.read("src/main.rs")), (STORE_RS.into(), MAIN_RS.into()));
    let no = p.rename("store.load", "other").unwrap_err();
    assert!(no.what.starts_with("other already stands for something there"), "{no:?}");
    untouched();
    assert!(p.rename("Store.load", "twice").unwrap_err().what.contains("src/store.rs:17"));
    untouched();
    assert!(p.rename("store.load", "fn").is_err(), "a word of the language");
    assert!(p.rename("store.load", "2x").is_err() && p.rename("nothing_here", "x").is_err());
    untouched();
    let dry = rename(&p.ask("store.load"), &Rename { to: "fetch", all: false, also: &[], dry: true }).unwrap();
    assert!(dry.starts_with("would rename store.load to fetch: 5 places in 2 files"), "{dry}");
    untouched();
}

#[test]
fn typescript_keeps_other_modules_and_the_keys_of_objects() {
    let api = "export const load = async (id: string) => {\n  return { id };\n};\n\nexport function all() {\n  return load(\"all\");\n}\n";
    let view = "import { load } from \"./api\";\nimport * as api from \"./api\";\n\nexport function View() {\n  const data = { load };\n  void api.load(\"x\");\n  return data.load(\"y\");\n}\n";
    let lib = "import { load } from \"js-yaml\";\n\nexport const read = (text: string) => load(text);\n";
    let p = Project::new("ts", &[("src/api.ts", api), ("src/view.ts", view), ("src/lib.ts", lib)]);
    p.rename("load", "fetchOne").unwrap();
    let want = ["export const fetchOne = async (id: string) => {", "return fetchOne(\"all\");"];
    assert_eq!(p.changed("src/api.ts", api), want);
    let want = ["import { fetchOne } from \"./api\";", "const data = { load: fetchOne };", "void api.fetchOne(\"x\");"];
    assert_eq!(p.changed("src/view.ts", view), want);
    assert_eq!(p.read("src/lib.ts"), lib);
}

#[test]
fn python_follows_imports_and_fields_set_in_a_method() {
    let shop = "class Shop:\n    def __init__(self, limit):\n        self.limit = limit\n\n    def is_full(self, count):\n        return count >= self.limit\n\n\ndef open_shop(limit=3):\n    return Shop(limit)\n";
    let app = "from shop import open_shop\n\n\ndef main():\n    s = open_shop(limit=5)\n    return s.is_full(5)\n";
    let p = Project::new("py", &[("shop.py", shop), ("app.py", app)]);
    p.rename("open_shop", "start").unwrap();
    assert_eq!(p.changed("shop.py", shop), ["def start(limit=3):"]);
    assert_eq!(p.changed("app.py", app), ["from shop import start", "s = start(limit=5)"]);
    undo(&p.base, &p.root).unwrap();
    p.rename("Shop.limit", "most").unwrap();
    assert_eq!(p.changed("shop.py", shop), ["self.most = limit", "return count >= self.most"]);
    assert_eq!(p.read("app.py"), app);
    undo(&p.base, &p.root).unwrap();
    p.rename("Shop.is_full", "is_closed").unwrap();
    assert_eq!(p.changed("app.py", app), ["return s.is_closed(5)"], "only one thing has such a name");
}

#[test]
fn a_java_class_takes_its_file_along() {
    let animal = "package zoo;\n\npublic interface Animal {\n    String sound();\n}\n";
    let dog = "package zoo;\n\npublic class Dog implements Animal {\n    public Dog() {}\n\n    @Override\n    public String sound() {\n        return \"wuff\";\n    }\n\n    @Override\n    public String toString() {\n        return sound();\n    }\n}\n";
    let main = "package app;\n\nimport zoo.Dog;\n\nclass Main {\n    void run() {\n        Dog dog = new Dog();\n        dog.sound();\n    }\n}\n";
    let files = [("zoo/Animal.java", animal), ("zoo/Dog.java", dog), ("app/Main.java", main)];
    let p = Project::new("java", &files);
    let said = p.rename("Dog", "Hound").unwrap();
    assert!(said.contains("zoo/Dog.java is now zoo/Hound.java"), "{said}");
    assert!(!p.root.join("zoo/Dog.java").exists());
    assert_eq!(p.changed("zoo/Hound.java", dog), ["public class Hound implements Animal {", "public Hound() {}"]);
    assert_eq!(p.changed("app/Main.java", main), ["import zoo.Hound;", "Hound dog = new Hound();"]);
    undo(&p.base, &p.root).unwrap();
    assert_eq!((p.read("zoo/Dog.java"), p.root.join("zoo/Hound.java").exists()), (dog.to_string(), false));

    p.rename("Animal.sound", "noise").unwrap();
    assert_eq!(p.changed("zoo/Animal.java", animal), ["String noise();"]);
    assert_eq!(p.changed("zoo/Dog.java", dog), ["public String noise() {", "return noise();"]);
    assert_eq!(p.changed("app/Main.java", main), ["dog.noise();"]);
    let no = p.rename("toString", "text").unwrap_err();
    assert!(no.what.contains("which is not in this project"), "{no:?}");
    let now = p.read("zoo/Dog.java");
    replace(&p.ask("Dog.Dog"), "public Dog() {\n    super();\n}").unwrap();
    assert_eq!(p.read("zoo/Dog.java"), now.replace("public Dog() {}", "public Dog() {\n        super();\n    }"));
}

#[test]
fn a_whole_function_is_replaced_added_and_deleted() {
    let p = Project::new("parts", &[("src/store.rs", STORE_RS), ("src/main.rs", MAIN_RS)]);
    let said = replace(&p.ask("Store.twice"), "pub fn twice(&self) -> String {\n    self.load().repeat(2)\n}").unwrap();
    assert!(said.starts_with("replaced src/store.rs:17 method Store.twice: 3 lines became 3 lines"), "{said}");
    let now = "    pub fn twice(&self) -> String {\n        self.load().repeat(2)\n    }\n}\n";
    assert!(p.read("src/store.rs").ends_with(now), "{}", p.read("src/store.rs"));

    // The comment stays, unless the new text brings its own.
    replace(&p.ask("Store.load"), "pub fn load(&self) -> String {\n    String::new()\n}").unwrap();
    assert!(
        p.read("src/store.rs")
            .contains("    /// Loads its file.\n    pub fn load(&self) -> String {\n        String::new()")
    );
    replace(&p.ask("Store.load"), "/// Nothing.\npub fn load(&self) -> String {\n    String::new()\n}").unwrap();
    let text = p.read("src/store.rs");
    assert!(text.contains("{\n    /// Nothing.\n    pub fn load(&self)") && !text.contains("Loads its file"), "{text}");

    let no = replace(&p.ask("Store.load"), "pub fn load(&self) -> String {").unwrap_err();
    assert!(no.what.contains("would not be valid rust"), "{no:?}");
    assert_eq!(p.read("src/store.rs"), text);

    let said = insert(&p.ask("Store.load"), "fn one(&self) {}", false).unwrap();
    assert!(p.read("src/store.rs").contains("    }\n\n    fn one(&self) {}\n\n    pub fn twice"), "{said}");
    insert(&p.ask("Store.load"), "fn zero(&self) {}", true).unwrap();
    assert!(p.read("src/store.rs").contains("    fn zero(&self) {}\n\n    /// Nothing.\n    pub fn load"));

    delete(&p.ask("Store.zero")).unwrap();
    delete(&p.ask("Store.one")).unwrap();
    assert_eq!(p.read("src/store.rs"), text);
    let no = delete(&p.ask("store.load")).unwrap_err();
    assert!(no.what.contains("is still used at") && no.what.contains("src/main.rs:6"), "{no:?}");
    delete(&Ask { yes: true, ..p.ask("store.load") }).unwrap();
    assert!(p.read("src/store.rs").starts_with("#[derive(Default)]\npub struct Store {"), "{}", p.read("src/store.rs"));
}

#[test]
fn python_functions_keep_their_depth_and_their_decorators() {
    let shop = "class Shop:\n    @property\n    def name(self):\n        \"\"\"Its name.\"\"\"\n        return \"a\"\n\n    def size(self):\n        return 1\n\n\ndef main():\n    return Shop()\n";
    let p = Project::new("pyparts", &[("shop.py", shop)]);
    replace(&p.ask("Shop.name"), "def name(self):\n    return \"b\"\n").unwrap();
    let want = "    @property\n    def name(self):\n        return \"b\"\n\n    def size";
    assert!(p.read("shop.py").contains(want), "{}", p.read("shop.py"));
    insert(&p.ask("main"), "def stop():\n    pass\n", false).unwrap();
    assert!(p.read("shop.py").ends_with("    return Shop()\n\n\ndef stop():\n    pass\n"), "{}", p.read("shop.py"));
    delete(&p.ask("Shop.size")).unwrap();
    assert!(p.read("shop.py").contains("        return \"b\"\n\n\ndef main():"), "{}", p.read("shop.py"));
}

#[test]
fn a_file_somebody_changed_since_is_not_taken_back() {
    let p = Project::new("undo", &[("src/store.rs", STORE_RS), ("src/main.rs", MAIN_RS)]);
    p.rename("Store.twice", "double").unwrap();
    let mine = p.read("src/store.rs") + "// more\n";
    fs::write(p.root.join("src/store.rs"), &mine).unwrap();
    assert!(undo(&p.base, &p.root).unwrap_err().what.contains("changed since then"));
    assert_eq!(p.read("src/store.rs"), mine);
}

#[test]
fn names_and_places_are_read_in_every_spelling() {
    use super::book::{is_word, split_name, split_place};
    assert_eq!(split_name("Store::load()"), (Some("Store"), "load"));
    assert_eq!(split_name("a.b.Store.load"), (Some("Store"), "load"));
    assert_eq!(split_name("load"), (None, "load"));
    assert_eq!(split_place("./src\\a.rs:12"), ("src/a.rs".to_string(), Some(12)));
    assert_eq!(split_place("C:/x/a.rs"), ("C:/x/a.rs".to_string(), None));
    assert!(is_word("_x$1") && !is_word("1x") && !is_word("a-b") && !is_word(""));
}
