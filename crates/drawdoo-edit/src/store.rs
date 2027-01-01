//! Drawdoo's files. They live in spaces, which the code still calls ideks, their name before: an idek is a folder (in the drawdoos folder, `dir`) that holds the files of one
//! piece of work: its drawdoos (`<name>.draw`, the drawdoo as it is now, with what each object looks like for the AI
//! that reads it, and `<name>.draw.tcore`, every step that led there) and its pictures (`pictures\`), with
//! `_space\id.json` that says which idek it is and which drawdoo opens with it. All of them are in Umodo's file formats,
//! read and written by draw-core (`draw_core::file`), as any app does; the numbers, the recent ideks and the pictures
//! are Drawdoo's.
//!
//! Drawdoos are numbered like recodoos: one more than the highest number ever given (`.last-drawdoo-number`, in `dir`),
//! never used twice; ideks likewise (`space-#####`, `.last-space-number`). Snips (LWin+RButton) go to ideks of their own,
//! `snips\snip-#####` (`snips\.last-snip-number`; their drawdoos share the common drawdoo numbers): see `new_snip_idek`.
//! A folder whose name is not a number after its prefix (a literal `snip-#####`) is not counted.
//!
//! Nothing is kept open. If another program changes a drawdoo while it is open here, saving takes in what it did.
//! Saving has a thread of its own, since a disk that was asleep needs seconds to wake up.

use draw_core::file::{self as dfile, Open};
use crate::describe;
use crate::model::{Doc, Id, Ids, Object, Space};
use crate::ops::{History, Op};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

/// What a drawdoo is called until it is saved for the first time.
const NEW: &str = "new drawdoo";
const OF_CANVAS: &str = "It belongs to its canvas, and has no name of its own";

pub struct Store {
    /// The drawdoos folder: the ideks and the counters.
    pub dir: PathBuf,
    /// The idek open now (a folder in `dir`; made when its first drawdoo is first saved).
    pub idek: PathBuf,
    /// The ID of the open idek, by which it is found again when another program has renamed it.
    id: Option<String>,
    /// The files of the drawdoo that is open.
    files: Files,
    /// When its file was written and how long it was, when `has_news` looked at it last.
    looked: Option<(std::time::SystemTime, u64)>,
}

enum Files {
    Here(Box<Open>),
    /// They are being saved.
    Away { back: Receiver<Back>, names: HashMap<Id, String> },
    /// That is done, and nobody has looked at it yet.
    Back(Box<Back>),
}

struct Back {
    open: Open,
    done: Done,
}

/// What came of saving.
pub struct Done {
    /// What the drawdoo is called.
    pub name: String,
    /// The folder of its idek, which another program may have renamed.
    idek: PathBuf,
    /// If another program had changed it meanwhile: what it holds now, and its steps.
    pub saved: Result<Option<(Doc, Vec<Op>)>, String>,
    /// How many of the history's steps are written down.
    pub steps: usize,
    /// The numbers that were free when saving began.
    pub ids: Ids,
}

/// An idek in the recent ideks menu (F1).
#[derive(Clone, Debug)]
pub struct Recent {
    pub name: String,
    pub path: PathBuf,
    pub modified: std::time::SystemTime,
    pub objects: usize,
}

/// A name made safe for a Windows file or folder.
pub fn clean_name(wanted: &str) -> String {
    let mut clean: String = wanted.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { '-' } else { c }).collect();
    clean = clean.trim().trim_end_matches('.').to_string();
    clean
}

/// The same, or why it can't be one.
fn usable(wanted: &str) -> Result<String, String> {
    let clean = clean_name(wanted);
    let stem = clean.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let port = |d: &str| stem.strip_prefix(d).is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']));
    if clean.is_empty() {
        Err("A name can't be empty".into())
    } else if matches!(&*stem, "CON" | "PRN" | "AUX" | "NUL") || port("COM") || port("LPT") {
        Err(format!("Windows keeps the name \"{clean}\" for itself"))
    } else if clean.chars().count() > 150 {
        Err("That name is too long".into())
    } else {
        Ok(clean)
    }
}

/// What to say to somebody who wanted another name than the one that came of it. None: it is the one.
pub fn why_other(wanted: &str, now: &str) -> Option<String> {
    let wanted = wanted.trim();
    (wanted != now).then(|| {
        let why = if clean_name(wanted) == wanted { format!("there is one called \"{wanted}\" already") } else { r#"a name can't have < > : " / \ | ? * in it, or a dot at its end"#.into() };
        format!("It is called \"{now}\" now: {why}")
    })
}

/// Where a drawdoo is, if another program has renamed it or its idek since: the idek is known by the ID in it, the drawdoo by
/// the moment in which it was made.
fn moved(idek: &Path, id: Option<&str>, name: &str, made: i64) -> Option<(PathBuf, String)> {
    let home = if idek.is_dir() { idek.to_path_buf() } else { Store::ideks_in(idek.parent()?).into_iter().find(|f| id.is_some() && dfile::read_space(f).map(|s| s.id).as_deref() == id)? };
    if dfile::path_of(&home, name).exists() {
        return (home != idek).then(|| (home, name.to_string()));
    }
    let mut same = dfile::drawdoos(&home).into_iter().filter(|f| f.made == made);
    let one = same.next()?;
    same.next().is_none().then_some((home, one.name))
}

fn modified(p: &Path) -> Option<std::time::SystemTime> {
    fs::metadata(p).ok()?.modified().ok()
}

fn folder_name(p: &Path) -> String {
    p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string()
}

/// What is drawn on a canvas itself is kept with the canvas, in the `_space` of its space. That folder is no space of its own, and the
/// drawdoo has no name that anybody gives it.
fn is_of_canvas(folder: &Path) -> bool {
    folder.components().any(|c| c.as_os_str() == "_space")
}

/// A folder that is an idek.
pub fn is_idek(p: &Path) -> bool {
    dfile::space_file(p).is_file()
}

impl Store {
    /// The drawdoos folder (made if missing). No idek is open yet (`open_idek` or `new_idek`).
    pub fn new(dir: PathBuf) -> Result<Store, String> {
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Store { idek: dir.join("space-00000"), dir, id: None, files: Files::Here(Box::default()), looked: None })
    }

    /// The open idek's name (its folder's).
    pub fn idek_name(&self) -> String {
        folder_name(&self.idek)
    }

    /// Where a drawdoo of the open idek is.
    pub fn path_of(&self, name: &str) -> PathBuf {
        dfile::path_of(&self.idek, name)
    }

    /// What an object of the open drawdoo is called in its file. None: it is new, and the drawdoo is just being saved.
    pub fn id_of(&mut self, id: Id) -> Option<String> {
        match &mut self.files {
            Files::Here(open) => Some(open.give_name(id).to_string()),
            Files::Back(b) => Some(b.open.give_name(id).to_string()),
            Files::Away { names, .. } => names.get(&id).cloned(),
        }
    }

    /// Why the open drawdoo can't be saved (a newer version wrote it). None: it can.
    pub fn only_look(&self) -> Option<&str> {
        match &self.files {
            Files::Here(open) => open.only_look(),
            _ => None,
        }
    }

    fn ideks_in(folder: &Path) -> Vec<PathBuf> {
        let Ok(rd) = fs::read_dir(folder) else { return Vec::new() };
        rd.flatten().map(|e| e.path()).filter(|p| is_idek(p)).collect()
    }

    /// Where the snips' ideks are: `snips` in the drawdoos folder.
    pub fn snips_dir(&self) -> PathBuf {
        self.dir.join("snips")
    }

    /// Every idek: the drawdoos folder's and the snips'.
    fn all_ideks(&self) -> Vec<PathBuf> {
        let mut all = Store::ideks_in(&self.dir);
        all.extend(Store::ideks_in(&self.snips_dir()));
        all
    }

    /// The open idek is a snip idek (in `snips`).
    pub fn in_snip_idek(&self) -> bool {
        self.idek.parent() == Some(self.snips_dir().as_path())
    }

    /// The open idek holds nothing but what `is_snip` says is a snip: in the open drawdoo `doc`, and in its
    /// other drawdoos' files.
    pub fn holds_only(&self, doc: &Doc, is_snip: impl Fn(&Object) -> bool) -> bool {
        if !doc.objects.iter().all(&is_snip) {
            return false;
        }
        dfile::drawdoos(&self.idek).iter().filter(|e| e.name != doc.name).all(|e| Store::read(&e.path).map(|d| d.objects.iter().all(&is_snip)).unwrap_or(true))
    }

    /// The number after `prefix` in a name (None: not a number, like a literal `snip-#####`).
    fn number_of(name: &str, prefix: &str) -> Option<u64> {
        name.strip_prefix(prefix).filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).and_then(|n| n.parse::<u64>().ok())
    }

    /// One more than the highest number given: the one in the `counter` file, and those that are `taken`. Kept in the
    /// counter.
    fn next(counter: &Path, taken: impl Iterator<Item = u64>) -> u64 {
        // Before they were called spaces, it had another name.
        let before = counter.with_file_name(counter.file_name().and_then(|n| n.to_str()).unwrap_or("").replace("space", "idek"));
        let read = |p: &Path| fs::read_to_string(p).ok().and_then(|t| t.trim().parse::<u64>().ok());
        let had = read(counter).or_else(|| read(&before)).unwrap_or(0);
        let n = taken.fold(had, u64::max) + 1;
        if counter.parent().is_some_and(|p| fs::create_dir_all(p).is_ok()) {
            let _ = fs::write(counter, format!("{n}\n"));
        }
        n
    }

    /// The same for the folders `<prefix>#####` in `folder`, whether they are ideks yet or not.
    fn next_folder(folder: &Path, counter: &str, prefix: &str) -> PathBuf {
        let there = fs::read_dir(folder).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).filter_map(|e| Store::number_of(e.file_name().to_str()?, prefix));
        folder.join(format!("{prefix}{:05}", Store::next(&folder.join(counter), there)))
    }

    /// A new idek (its folder is made when its drawdoo is first saved).
    pub fn new_idek(&mut self) {
        self.idek = Store::next_folder(&self.dir, ".last-space-number", "space-");
    }

    /// A new snip idek, `snips\snip-#####`.
    pub fn new_snip_idek(&mut self) {
        self.idek = Store::next_folder(&self.snips_dir(), ".last-snip-number", "snip-");
    }

    /// One more than the highest drawdoo number ever given (kept in .last-drawdoo-number).
    fn next_number(dir: &Path, idek: &Path) -> u64 {
        let folders = [Store::ideks_in(dir), Store::ideks_in(&dir.join("snips")), vec![idek.into()]].concat();
        let names = folders.iter().flat_map(|f| fs::read_dir(f).into_iter().flatten().flatten()).filter_map(|e| Store::number_of(dfile::name_of(&e.path())?, "drawdoo-"));
        Store::next(&dir.join(".last-drawdoo-number"), names)
    }

    /// The ideks changed last (by their newest file), newest first, at most `limit`.
    pub fn recent(&self, limit: usize) -> Vec<Recent> {
        let mut all: Vec<(std::time::SystemTime, PathBuf)> = self
            .all_ideks()
            .into_iter()
            .map(|f| {
                let newest = fs::read_dir(&f).ok().into_iter().flatten().flatten().filter_map(|e| modified(&e.path())).max();
                (newest.or_else(|| modified(&f)).unwrap_or(std::time::UNIX_EPOCH), f)
            })
            .collect();
        all.sort_by(|a, b| b.0.cmp(&a.0));
        all.truncate(limit);
        let count = |p: PathBuf| serde_json::from_str::<Value>(&fs::read_to_string(p).ok()?).ok()?["objects"].as_array().map(|a| a.len());
        all.into_iter().map(|(m, f)| Recent { name: folder_name(&f), objects: dfile::current(&f).and_then(count).unwrap_or(0), path: f, modified: m }).collect()
    }

    /// Opens an idek: its drawdoo (None: it has none yet; start a new one).
    pub fn open_idek(&mut self, folder: &Path) -> Result<Option<(Doc, Vec<Op>)>, String> {
        if !folder.is_dir() {
            return Err(format!("{} is not a folder", folder.display()));
        }
        match dfile::current(folder) {
            Some(p) => self.load(&p).map(Some),
            None => {
                self.idek = folder.to_path_buf();
                Ok(None)
            }
        }
    }

    /// Opens a drawdoo; its folder is its idek.
    pub fn load(&mut self, path: &Path) -> Result<(Doc, Vec<Op>), String> {
        let (mut open, mut doc) = Open::load(path)?;
        let ops = open.ops(&mut doc);
        (self.files, self.idek) = (Files::Here(Box::new(open)), path.parent().unwrap_or(Path::new("")).to_path_buf());
        self.id = dfile::read_space(&self.idek).map(|s| s.id);
        Ok((doc, ops))
    }

    /// Goes on with the drawdoo where it is now, if another program has renamed it or its idek. True: one has.
    pub fn follow(&mut self, doc: &mut Doc) -> bool {
        if !doc.on_disk || self.saving() {
            return false;
        }
        let Some((idek, name)) = moved(&self.idek, self.id.as_deref(), &doc.name, doc.created) else { return false };
        (self.idek, doc.name) = (idek, name);
        true
    }

    /// Another program has written the open drawdoo since it was read or saved here last.
    pub fn has_news(&mut self, doc: &Doc) -> bool {
        let p = self.path_of(&doc.name);
        let Files::Here(open) = &self.files else { return false };
        let at = fs::metadata(&p).ok().filter(|_| doc.on_disk).and_then(|m| Some((m.modified().ok()?, m.len())));
        if at.is_none() || at == self.looked {
            return false;
        }
        // A file that can't be read just now is looked at again, and so is one with news until they are taken in.
        let other = open.is_other(&p);
        if other == Some(false) {
            self.looked = at;
        }
        other == Some(true)
    }

    /// What a drawdoo holds, without opening it.
    pub fn read(path: &Path) -> Result<Doc, String> {
        Open::load(path).map(|o| o.1)
    }

    /// A new, empty drawdoo (it gets its number and file when first saved).
    pub fn new_doc(&mut self, now: i64, space: Space) -> Doc {
        self.files = Files::Here(Box::default());
        Doc::new(NEW.into(), now, space)
    }

    /// The idek's folder made (on its first save), with which drawdoo opens with it.
    fn ensure_idek(idek: &Path, name: &str) -> Result<(), String> {
        if is_of_canvas(idek) {
            return fs::create_dir_all(idek).map_err(|e| format!("{}: {e}", idek.display()));
        }
        dfile::write_space(idek, Some(name).filter(|n| *n != NEW), None).map(drop)
    }

    /// The drawdoo is being saved.
    pub fn saving(&self) -> bool {
        !matches!(self.files, Files::Here(_))
    }

    /// Begins to write down what is new, on a thread of its own. `ready`: called there when it is done; what came of it is
    /// then to be had with `finish`. False: there is nothing to write, or a save is under way.
    pub fn start(&mut self, doc: &Doc, history: &History, ready: impl FnOnce() + Send + 'static) -> bool {
        if history.unflushed().is_empty() || self.saving() {
            return false;
        }
        let (tx, back) = channel();
        let Files::Here(mut open) = std::mem::replace(&mut self.files, Files::Away { back, names: HashMap::new() }) else { return false };
        if let Files::Away { names, .. } = &mut self.files {
            names.extend(doc.objects.iter().map(|o| (o.id, open.give_name(o.id).to_string())));
        }
        let (doc, new, steps) = (doc.clone(), history.unflushed().to_vec(), history.ops.len());
        let (dir, idek, id) = (self.dir.clone(), self.idek.clone(), self.id.clone());
        let work = move || {
            let now = moved(&idek, id.as_deref(), &doc.name, doc.created).filter(|_| doc.on_disk);
            let (idek, name) = match now {
                Some(n) => n,
                None if doc.name == NEW => (idek.clone(), format!("drawdoo-{:05}", Store::next_number(&dir, &idek))),
                None => (idek, doc.name.clone()),
            };
            let saved = Store::ensure_idek(&idek, &name).and_then(|()| open.save(&dfile::path_of(&idek, &name), &doc, &new, |o| Some(describe::looks(o, &doc))));
            let saved = saved.map(|s| {
                s.joined.then(|| {
                    let mut now = open.doc(&name);
                    let ops = open.ops(&mut now);
                    (now, ops)
                })
            });
            let _ = tx.send(Back { open: *open, done: Done { name, idek, saved, steps, ids: doc.ids } });
            ready();
        };
        std::thread::Builder::new().name("save".into()).spawn(work).expect("the saving thread starts");
        true
    }

    /// The file of the open drawdoo, which is made here if nothing has been drawn yet. Whatever was is saved already.
    pub fn make(&mut self, doc: &mut Doc) -> Result<PathBuf, String> {
        if !doc.on_disk {
            let Files::Here(open) = &mut self.files else { return Err("It is just being saved".into()) };
            let name = if doc.name == NEW { format!("drawdoo-{:05}", Store::next_number(&self.dir, &self.idek)) } else { doc.name.clone() };
            Store::ensure_idek(&self.idek, &name)?;
            open.save(&dfile::path_of(&self.idek, &name), doc, &[], |o| Some(describe::looks(o, doc)))?;
            (doc.name, doc.on_disk) = (name, true);
            self.id = dfile::read_space(&self.idek).map(|s| s.id);
        }
        Ok(self.path_of(&doc.name))
    }

    /// Waits for a save that is under way.
    fn settle(&mut self) {
        if let Files::Away { back, .. } = &self.files {
            self.files = match back.recv() {
                Ok(b) => Files::Back(Box::new(b)),
                Err(_) => Files::Here(Box::default()),
            };
        }
    }

    /// What came of the save that was under way. `wait`: until it is done. None: there was none, or it isn't done yet.
    pub fn finish(&mut self, wait: bool) -> Option<Done> {
        if let Files::Away { back, .. } = &self.files {
            if wait {
                self.settle();
            } else {
                self.files = Files::Back(Box::new(back.try_recv().ok()?));
            }
        }
        match std::mem::replace(&mut self.files, Files::Here(Box::default())) {
            Files::Back(b) => {
                self.files = Files::Here(Box::new(b.open));
                self.idek.clone_from(&b.done.idek);
                self.id = dfile::read_space(&self.idek).map(|s| s.id);
                Some(b.done)
            }
            files => {
                self.files = files;
                None
            }
        }
    }

    /// Insert / Space+N: the drawdoo gets a new name, made safe for Windows and not taken in its idek.
    pub fn rename(&mut self, doc: &Doc, wanted: &str) -> Result<String, String> {
        if is_of_canvas(&self.idek) {
            return Err(OF_CANVAS.into());
        }
        let clean = usable(wanted)?;
        self.settle();
        let name = free(&clean, |n| n != doc.name && (self.path_of(n).exists() || self.idek.join(format!("{n}.draw.tcore")).exists()));
        if doc.on_disk && name != doc.name {
            dfile::rename(&self.path_of(&doc.name), &self.path_of(&name))?;
            dfile::write_space(&self.idek, Some(&name), None)?;
        }
        Ok(name)
    }

    /// Space+N: the idek's new name (its folder renamed where it is, in the drawdoos folder or `snips`; not one
    /// taken there).
    pub fn rename_idek(&mut self, wanted: &str) -> Result<String, String> {
        if is_of_canvas(&self.idek) {
            return Err(OF_CANVAS.into());
        }
        let clean = usable(wanted)?;
        self.settle();
        let parent = self.idek.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| self.dir.clone());
        let name = free(&clean, |n| n != self.idek_name() && parent.join(n).exists());
        let to = parent.join(&name);
        if self.idek.exists() && to != self.idek {
            fs::rename(&self.idek, &to).map_err(|e| format!("{}: {e}", self.idek.display()))?;
        }
        self.idek = to;
        Ok(name)
    }

    /// Save As: the idek copied whole into a new folder (`to`), which becomes the open one. It is an idek of its own.
    pub fn save_idek_as(&mut self, to: &Path, doc: &Doc) -> Result<String, String> {
        if to.exists() && fs::read_dir(to).map(|mut d| d.next().is_some()).unwrap_or(false) {
            return Err(format!("{} is there already", to.display()));
        }
        self.settle();
        fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
        let was = dfile::read_space(&self.idek).map(|i| i.id);
        if self.idek.exists() {
            copy_dir(&self.idek, to)?;
        }
        self.id = Some(dfile::write_space(to, doc.on_disk.then_some(&doc.name), was.as_deref())?.id);
        self.idek = to.to_path_buf();
        Ok(self.idek_name())
    }

    /// A picture's name that isn't taken in the idek's pictures folder.
    fn picture_name(&mut self, stem: &str, ext: &str, doc: &Doc) -> Result<String, String> {
        self.settle();
        Store::ensure_idek(&self.idek, &doc.name)?;
        fs::create_dir_all(self.idek.join("pictures")).map_err(|e| e.to_string())?;
        let stem = clean_name(stem);
        let there = |n: &str| self.idek.join("pictures").join(format!("{n}.{ext}")).exists();
        Ok(format!("pictures/{}.{ext}", free(if stem.is_empty() { "picture" } else { &stem }, there)))
    }

    /// A picture file copied into the idek's pictures folder: its path from the idek.
    pub fn add_picture(&mut self, src: &Path, doc: &Doc) -> Result<String, String> {
        let part = |p: Option<&std::ffi::OsStr>| p.and_then(|n| n.to_str()).unwrap_or("").to_string();
        let ext = Some(part(src.extension()).to_ascii_lowercase()).filter(|e| !e.is_empty()).unwrap_or("png".into());
        let rel = self.picture_name(&part(src.file_stem()), &ext, doc)?;
        fs::copy(src, self.idek.join(&rel)).map_err(|e| format!("{}: {e}", src.display()))?;
        Ok(rel)
    }

    /// Picture bytes (a clipboard image, a screenshot) saved into the idek's pictures folder as `stem`.png.
    pub fn add_picture_bytes(&mut self, png: &[u8], stem: &str, doc: &Doc) -> Result<String, String> {
        let rel = self.picture_name(stem, "png", doc)?;
        fs::write(self.idek.join(&rel), png).map_err(|e| e.to_string())?;
        Ok(rel)
    }

    /// Leaving a drawdoo: one that never had a step goes; one with a history but nothing left on it moves to .deleted
    /// (Mindoo may still want its steps). An idek left with nothing else goes too.
    pub fn leave(&mut self, doc: &Doc, history: &History) {
        self.settle();
        // Something may have been drawn on it elsewhere since.
        let is_empty = |s: &Store| Store::read(&s.path_of(&doc.name)).is_ok_and(|d| d.objects.is_empty());
        if doc.on_disk && doc.objects.is_empty() && self.only_look().is_none() && is_empty(self) {
            let drawdoo = self.path_of(&doc.name);
            if history.ops.is_empty() {
                let _ = fs::remove_file(drawdoo);
            } else {
                let bin = self.dir.join(".deleted");
                let _ = fs::create_dir_all(&bin);
                let name = free(&doc.name, |n| dfile::path_of(&bin, n).exists());
                // Its folder and `.deleted` are on the same disk.
                let to = dfile::path_of(&self.idek, &name);
                if (name == doc.name || dfile::rename(&drawdoo, &to).is_ok()) && fs::rename(&to, dfile::path_of(&bin, &name)).is_ok() {
                    let steps = format!("{name}.draw.tcore");
                    let _ = fs::rename(self.idek.join(&steps), bin.join(&steps));
                }
            }
        }
        // A space with nothing but its `_space` (and an empty pictures folder) goes.
        if is_idek(&self.idek) {
            let entries = |p: &Path| fs::read_dir(p).map(|rd| rd.flatten().map(|e| e.path()).collect::<Vec<_>>()).unwrap_or_default();
            let nothing = |p: &PathBuf| if ["_space", "_idek"].contains(&folder_name(p).as_str()) { entries(p).iter().all(|f| folder_name(f) == "id.json") } else { p.is_dir() && entries(p).is_empty() };
            if entries(&self.idek).iter().all(nothing) {
                let _ = fs::remove_dir_all(&self.idek);
            }
        }
    }
}

/// `name`, or `name (2)` and so on if it is `taken`.
fn free(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let more = (2..).map(|k| format!("{name} ({k})"));
    std::iter::once(name.to_string()).chain(more).find(|n| !taken(n)).unwrap_or_default()
}

/// A folder's files and subfolders copied into another.
fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    for e in fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        let dest = to.join(e.file_name());
        if p.is_dir() {
            fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
            copy_dir(&p, &dest)?;
        } else {
            fs::copy(&p, &dest).map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Kind, Picture, Point};
    use crate::ops::Change;
    use serde_json::json;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("drawdoo-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    /// Draws a line in the drawdoo, as a step.
    fn draws(doc: &mut Doc, history: &mut History, t: i64) -> Id {
        let id = doc.ids.object();
        let mut o = Object::new(id, Kind::Line, t);
        o.points = vec![Point::new(doc.ids.point(), 0.0, 0.0, 2.0, 0.0, t), Point::new(doc.ids.point(), 100.0, 0.0, 2.0, 0.0, t)];
        doc.objects.push(o.clone());
        history.push(doc, Op { t, action: "drew".into(), note: format!("drew line-{id}"), changes: vec![Change { id, before: None, after: Some(o) }], ..Op::default() });
        id
    }

    /// Saves and waits. What another program had done comes back.
    fn save(st: &mut Store, doc: &mut Doc, h: &mut History) -> Option<(Doc, Vec<Op>)> {
        if !st.start(doc, h, || ()) {
            return None;
        }
        assert!(st.saving() && !st.start(doc, h, || ()));
        let done = st.finish(true).unwrap();
        assert!(!st.saving() && st.finish(true).is_none());
        (doc.name, doc.on_disk, h.flushed) = (done.name, true, done.steps);
        done.saved.unwrap()
    }

    #[test]
    fn snip_ideks_have_their_own_numbers_and_a_literal_example_folder_is_not_counted() {
        let dir = folder("snips");
        let mut st = Store::new(dir.clone()).unwrap();
        // The user's example of the layout, literally named: not a number.
        fs::create_dir_all(dir.join("snips").join("snip-#####")).unwrap();
        fs::create_dir_all(dir.join("space-00007")).unwrap();
        st.new_snip_idek();
        assert_eq!(st.idek, dir.join("snips").join("snip-00001"));
        assert!(st.in_snip_idek());
        assert_eq!(fs::read_to_string(dir.join("snips").join(".last-snip-number")).unwrap().trim(), "1");
        st.new_snip_idek();
        assert_eq!(st.idek, dir.join("snips").join("snip-00002"));
        // Work ideks keep their own counter.
        st.new_idek();
        assert_eq!(st.idek, dir.join("space-00008"));
        assert!(!st.in_snip_idek());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_drawdoo_in_a_snip_idek_takes_the_common_drawdoo_numbers_and_shows_in_the_recent_ideks() {
        let dir = folder("numbers");
        let mut st = Store::new(dir.clone()).unwrap();
        st.new_idek();
        let mut a = st.new_doc(0, Space::default());
        let mut h = History::default();
        assert!(save(&mut st, &mut a, &mut h).is_none());
        assert!(!a.on_disk && !st.idek.exists(), "nothing to keep yet");
        draws(&mut a, &mut h, 1);
        save(&mut st, &mut a, &mut h);
        assert_eq!((a.on_disk, a.name.as_str()), (true, "drawdoo-00001"));
        st.new_snip_idek();
        let mut b = st.new_doc(0, Space::default());
        let mut h2 = History::default();
        draws(&mut b, &mut h2, 2);
        save(&mut st, &mut b, &mut h2);
        assert_eq!(b.name, "drawdoo-00002");
        assert!(dir.join("snips").join("snip-00001").join("drawdoo-00002.draw").exists());
        let recent = st.recent(10);
        let names: Vec<(&str, usize)> = recent.iter().map(|r| (r.name.as_str(), r.objects)).collect();
        assert!(names.contains(&("snip-00001", 1)) && names.contains(&("space-00001", 1)), "{names:?}");
        assert!(!st.holds_only(&b, |_| false));
        assert!(st.holds_only(&b, |_| true));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_another_program_renames_goes_on_under_its_new_name() {
        let dir = folder("renamed");
        let mut st = Store::new(dir.clone()).unwrap();
        st.new_idek();
        let (mut doc, mut h) = (st.new_doc(1_234_567, Space::default()), History::default());
        draws(&mut doc, &mut h, 1_234_600);
        save(&mut st, &mut doc, &mut h);
        assert!(!st.follow(&mut doc));
        // Somebody else, who has only its path.
        let other = |p: &Path, f: &dyn Fn(&mut Store, &Doc)| {
            let mut st = Store::new(dir.clone()).unwrap();
            let (doc, _) = st.load(p).unwrap();
            f(&mut st, &doc);
        };
        other(&st.path_of(&doc.name), &|st, doc| assert_eq!(st.rename(doc, "Plan").unwrap(), "Plan"));
        assert!(st.follow(&mut doc));
        assert_eq!(doc.name, "Plan");
        other(&st.path_of("Plan"), &|st, _| assert_eq!(st.rename_idek("Garden").unwrap(), "Garden"));
        assert!(st.follow(&mut doc));
        assert_eq!((st.idek_name().as_str(), st.path_of(&doc.name).exists()), ("Garden", true));
        // Nobody looked: saving finds it too, and nothing is left under the old names.
        other(&st.path_of("Plan"), &|st, doc| {
            st.rename(doc, "Beds").unwrap();
            st.rename_idek("Yard").unwrap();
        });
        draws(&mut doc, &mut h, 1_235_000);
        save(&mut st, &mut doc, &mut h);
        assert_eq!((st.idek_name().as_str(), doc.name.as_str()), ("Yard", "Beds"));
        assert!(!dir.join("Garden").exists() && !dir.join("space-00001").exists());
        assert_eq!((dfile::drawdoos(&st.idek).len(), Store::read(&st.path_of("Beds")).unwrap().objects.len()), (1, 2));
        // Names that can't be used, and what is said of those that could only be used in part.
        for n in ["", " . ", "nul", "COM3.txt", &"x".repeat(200)] {
            assert!(st.rename(&doc, n).is_err() && st.rename_idek(n).is_err(), "{n}");
        }
        assert_eq!(st.rename(&doc, "a/b").unwrap(), "a-b");
        assert!(why_other("a/b", "a-b").unwrap().contains("can't have") && why_other("a", "a (2)").unwrap().contains("already") && why_other(" a ", "a").is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn somebody_else_goes_on_with_a_drawdoo() {
        let dir = folder("both");
        let mut st = Store::new(dir.clone()).unwrap();
        st.new_idek();
        let mut doc = st.new_doc(1_000, Space::default());
        // It gets its file before anything is drawn.
        let p = st.make(&mut doc).unwrap();
        assert!(p.exists() && doc.on_disk && doc.name == "drawdoo-00001" && st.make(&mut doc).unwrap() == p);
        assert!(!st.has_news(&doc));
        let mut other = Store::new(dir.clone()).unwrap();
        let (mut theirs, ops) = other.load(&p).unwrap();
        let mut h = History::from_ops(ops);
        let id = draws(&mut theirs, &mut h, 2_000);
        save(&mut other, &mut theirs, &mut h);
        assert!(!other.has_news(&theirs), "what it wrote itself is none");
        assert!(st.has_news(&doc) && st.has_news(&doc), "until it is taken in");
        // Nothing had been drawn here. It doesn't go for that.
        st.leave(&doc, &History::default());
        assert!(p.exists());
        let (now, ops) = st.load(&p).unwrap();
        assert!(now.objects.len() == 1 && ops.len() == 1 && !st.has_news(&now));
        assert_eq!(now.objects[0].points.len(), theirs.get(id).unwrap().points.len());
        // Really empty, it goes.
        let mut doc = now;
        let mut h = History::from_ops(ops);
        let o = doc.objects.remove(0);
        h.push(&mut doc, Op { t: 3_000, action: "deleted".into(), changes: vec![Change { id: o.id, before: Some(o), after: None }], ..Op::default() });
        save(&mut st, &mut doc, &mut h);
        st.leave(&doc, &h);
        assert!(!p.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_is_drawn_on_a_canvas_itself_makes_no_space() {
        let dir = folder("canvas");
        let mut st = Store::new(dir.join("drawdoos")).unwrap();
        st.idek = dir.join("Trip/_space/idex");
        let mut doc = st.new_doc(1_000, Space::default());
        doc.name = "_".into();
        let mut h = History::default();
        draws(&mut doc, &mut h, 2_000);
        save(&mut st, &mut doc, &mut h);
        let p = dir.join("Trip/_space/idex/_.draw");
        assert!(p.is_file() && st.path_of(&doc.name) == p && !dir.join("Trip/_space/idex/_space").exists());
        assert!(st.rename(&doc, "Other").is_err() && st.rename_idek("Other").is_err() && p.is_file());
        let png = st.add_picture_bytes(b"x", "sun", &doc).unwrap();
        assert!(dir.join("Trip/_space/idex").join(png).is_file() && !dir.join("Trip/_space/idex/_space").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_drawdoo_is_opened_renamed_copied_and_left() {
        let dir = folder("life");
        let mut st = Store::new(dir.clone()).unwrap();
        st.new_idek();
        let mut doc = st.new_doc(1_000, Space::default());
        let mut h = History::default();
        let pic = st.add_picture_bytes(b"a picture", "one", &doc).unwrap();
        assert_eq!(pic, "pictures/one.png");
        assert_eq!(st.add_picture(&st.idek.join(&pic), &doc).unwrap(), "pictures/one (2).png");
        let id = draws(&mut doc, &mut h, 1_000);
        let before = doc.objects.clone();
        doc.get_mut(id).unwrap().picture = Some(Picture::new(pic, 4, 3));
        let change = Change { id, before: before.first().cloned(), after: doc.get(id).cloned() };
        h.push(&mut doc, Op { t: 2_000, action: "changed".into(), changes: vec![change], ..Op::default() });
        save(&mut st, &mut doc, &mut h);
        // The files as others read them.
        let text = |p: PathBuf| serde_json::from_str::<Value>(&fs::read_to_string(p).unwrap()).unwrap();
        let v = text(st.path_of("drawdoo-00001"));
        assert_eq!((&v["umodo"], &v["objects"][0]["looks"]["like"].is_string()), (&json!("draw/1"), &true));
        let idek = text(dfile::space_file(&st.idek));
        assert_eq!((&idek["umodo"], &idek["draw"]), (&json!("space/1"), &json!("drawdoo-00001.draw")));
        let called = st.id_of(id).unwrap();
        assert_eq!(v["objects"][0]["id"], called.as_str());
        // Renamed, with its history, and it still opens with its idek.
        let name = st.rename(&doc, "a: plan").unwrap();
        assert_eq!(name, "a- plan");
        doc.name = name;
        assert!(st.path_of("a- plan").exists() && st.idek.join("a- plan.draw.tcore").exists() && !st.path_of("drawdoo-00001").exists());
        assert_eq!(st.rename_idek("work").unwrap(), "work");
        // Another program changes it while it is open here.
        let (mut other, mut theirs) = Open::load(&st.path_of(&doc.name)).unwrap();
        let steps = other.ops(&mut theirs).len();
        assert_eq!(steps, 2);
        theirs.objects[0].name = "the plan".into();
        other.save(&st.path_of(&doc.name), &theirs, &[], |_| None).unwrap();
        draws(&mut doc, &mut h, 3_000);
        let (now, ops) = save(&mut st, &mut doc, &mut h).expect("something came from the other program");
        assert_eq!((now.objects.len(), now.objects[0].name.as_str(), ops.len()), (2, "the plan", 4));
        assert_eq!(now.objects[0].id, id, "objects keep their numbers");
        // A copy is an idek of its own.
        let was = dfile::read_space(&st.idek).unwrap();
        st.save_idek_as(&dir.join("copy"), &now).unwrap();
        let copy = dfile::read_space(&st.idek).unwrap();
        assert!(copy.id != was.id && copy.copy_of == Some(was.id) && copy.draw == was.draw);
        assert!(st.idek.join("pictures/one.png").exists());
        // Opened again, it is what it was.
        let mut again = Store::new(dir.clone()).unwrap();
        let (doc, ops) = again.open_idek(&dir.join("copy")).unwrap().unwrap();
        assert_eq!((doc.objects.len(), ops.len(), again.idek_name().as_str()), (2, 4, "copy"));
        // Everything taken away: its files go to .deleted. The idek stays, for its pictures.
        let mut h = History::from_ops(ops);
        let mut doc = doc;
        let gone = doc.objects.drain(..).map(|o| Change { id: o.id, before: Some(o), after: None }).collect();
        h.push(&mut doc, Op { t: 4_000, action: "deleted".into(), changes: gone, ..Op::default() });
        save(&mut again, &mut doc, &mut h);
        again.leave(&doc, &h);
        assert!(dir.join(".deleted/a- plan.draw").exists() && dir.join(".deleted/a- plan.draw.tcore").exists());
        assert!(dir.join("copy/pictures").exists());
        // Without pictures, nothing is left of it.
        again.new_idek();
        let mut doc = again.new_doc(0, Space::default());
        let mut h = History::default();
        draws(&mut doc, &mut h, 1);
        save(&mut again, &mut doc, &mut h);
        let o = doc.objects.remove(0);
        h.push(&mut doc, Op { t: 2, action: "deleted".into(), changes: vec![Change { id: o.id, before: Some(o), after: None }], ..Op::default() });
        save(&mut again, &mut doc, &mut h);
        again.leave(&doc, &h);
        assert!(!again.idek.exists() && dir.join(".deleted/drawdoo-00001 (2).draw").exists() | dir.join(".deleted/drawdoo-00002.draw").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
