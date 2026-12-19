//! The order vanilla writes a save in (`src/restore.c` and the helpers it
//! calls), producing records rather than live game state.

use nethack_content::Catalog;

use crate::sfdata::{Reader, Record, Schema};
use crate::ImportError;

/// `COLNO`, `ROWNO`.
pub const COLNO: usize = 80;
pub const ROWNO: usize = 21;
const MAXOCLASSES: usize = 18;
const MAX_NUM_WORMS: usize = 32;

/// Table sizes that follow the object, monster, and artifact lists.
#[derive(Debug, Clone, Copy)]
pub struct Counts {
    pub nummons: usize,
    pub num_objects: usize,
    pub nartifacts: usize,
    pub maxspell: usize,
}

impl Counts {
    pub fn from_catalog(cat: &Catalog) -> Counts {
        let first = cat.object_id("SPE_DIG").map_or(0, |k| k.0 as usize);
        let last = cat.object_id("SPE_BLANK_PAPER").map_or(0, |k| k.0 as usize);
        Counts { nummons: cat.monsters.len(), num_objects: cat.objects.len(), nartifacts: cat.artifacts.len(), maxspell: last - first + 1 }
    }
}

#[derive(Debug, Clone, Default)]
pub struct VObj {
    pub rec: Record,
    pub name: Option<String>,
    /// The monster a corpse or statue remembers (`OMONST`).
    pub monst: Option<Box<VMon>>,
    pub contents: Vec<VObj>,
}

#[derive(Debug, Clone, Default)]
pub struct VMon {
    pub rec: Record,
    pub name: Option<String>,
    pub egd: Option<Record>,
    pub epri: Option<Record>,
    pub eshk: Option<Record>,
    pub emin: Option<Record>,
    pub edog: Option<Record>,
    pub ebones: Option<Record>,
    pub inventory: Vec<VObj>,
}

#[derive(Debug, Clone, Default)]
pub struct VRoom {
    pub rec: Record,
    pub subrooms: Vec<VRoom>,
}

#[derive(Debug, Clone, Default)]
pub struct VEngraving {
    pub rec: Record,
    /// Actual, remembered, and pristine text.
    pub text: [String; 3],
}

/// One saved level (`getlev()`).
#[derive(Debug, Clone, Default)]
pub struct VLevel {
    pub dlvl: i64,
    /// `levl[x][y]` at `x * ROWNO + y`.
    pub locations: Vec<Record>,
    pub lastseentyp: Vec<i64>,
    pub stairs: Vec<Record>,
    pub updest: Record,
    pub dndest: Record,
    pub flags: Record,
    pub doors: Vec<Record>,
    pub rooms: Vec<VRoom>,
    pub timers: Vec<Record>,
    pub lights: Vec<Record>,
    pub monsters: Vec<VMon>,
    pub worms: Vec<Vec<(i64, i64)>>,
    pub traps: Vec<Record>,
    pub objects: Vec<VObj>,
    pub buried: Vec<VObj>,
    pub bill_objects: Vec<VObj>,
    pub engravings: Vec<VEngraving>,
    pub damage: Vec<Record>,
    pub bubbles: Vec<Record>,
    /// Zone type, then low and high corners.
    pub exclusions: Vec<[i64; 5]>,
}

impl VLevel {
    pub fn loc(&self, x: usize, y: usize) -> &Record {
        &self.locations[x * ROWNO + y]
    }
}

/// `restgamestate()`.
#[derive(Debug, Clone, Default)]
pub struct VGameState {
    pub moves: i64,
    pub context: Record,
    pub flags: Record,
    pub you: Record,
    pub ubirthday: String,
    pub killers: Vec<Record>,
    pub timers: Vec<Record>,
    pub invent: Vec<VObj>,
    pub ball_chain: Vec<VObj>,
    pub migrating_objects: Vec<VObj>,
    pub migrating_monsters: Vec<VMon>,
    pub mvitals: Vec<Record>,
    pub dungeons: Vec<Record>,
    pub tune: String,
    pub branches: Vec<Record>,
    pub level_info: Vec<Record>,
    pub special_levels: Vec<Record>,
    pub quest_status: Record,
    pub spells: Vec<Record>,
    pub artifacts: Vec<Record>,
    pub pl_character: String,
    pub pl_fruit: String,
    pub fruits: Vec<Record>,
    pub disco: Vec<i64>,
    pub objects: Vec<Record>,
    /// `#call` names by object index.
    pub called: Vec<(usize, String)>,
    pub messages: Vec<String>,
    pub gamelog: Vec<String>,
}

/// A whole save as sfctool lays it out.
#[derive(Debug, Clone, Default)]
pub struct VanillaSave {
    pub version: Record,
    /// `plname` followed by the `-Rol-Rac-Gen-Ali` suffix.
    pub plname: String,
    pub current: VLevel,
    pub state: VGameState,
    /// Other levels, by ledger number.
    pub levels: Vec<(i64, VLevel)>,
}

pub fn read_save(text: &str, schema: &Schema, counts: Counts) -> Result<VanillaSave, ImportError> {
    let mut r = Restorer { r: Reader::new(text, schema), c: counts };
    r.save()
}

struct Restorer<'a> {
    r: Reader<'a>,
    c: Counts,
}

impl Restorer<'_> {
    fn int(&mut self) -> Result<i64, ImportError> {
        self.r.num()
    }

    fn rec(&mut self, ty: &str) -> Result<Record, ImportError> {
        self.r.record(ty)
    }

    fn recs(&mut self, ty: &str, n: i64) -> Result<Vec<Record>, ImportError> {
        (0..n.max(0)).map(|_| self.rec(ty)).collect()
    }

    fn save(&mut self) -> Result<VanillaSave, ImportError> {
        // sfctool's header: the format letter, then the critical sizes.
        let indicator = self.r.text()?;
        if indicator != "a" {
            return Err(ImportError::Format(format!("not an exportascii save (indicator {indicator:?})")));
        }
        let count = self.r.chars()?.first().copied().unwrap_or(0) as usize;
        for _ in 0..count {
            self.int()?;
        }
        let version = self.rec("version_info")?;
        let size = self.int()?;
        if size <= 0 {
            return Err(ImportError::Format("missing player name".into()));
        }
        let plname = String::from_utf8_lossy(&self.r.chars()?).into_owned();
        let current = self.getlev()?;
        let state = self.restgamestate()?;
        let mut levels = Vec::new();
        while !self.r.at_end() {
            let ledger = self.int()?;
            if ledger < 0 {
                break;
            }
            levels.push((ledger, self.getlev()?));
        }
        Ok(VanillaSave { version, plname, current, state, levels })
    }

    // ----- objects and monsters -----

    fn restobjchn(&mut self) -> Result<Vec<VObj>, ImportError> {
        let mut chain = Vec::new();
        loop {
            if self.int()? == -1 {
                return Ok(chain);
            }
            let mut o = self.restobj()?;
            if o.rec.flag("cobj") {
                o.contents = self.restobjchn()?;
            }
            chain.push(o);
        }
    }

    fn restobj(&mut self) -> Result<VObj, ImportError> {
        let rec = self.rec("obj")?;
        let mut o = VObj { rec, ..Default::default() };
        if o.rec.flag("oextra") {
            if self.int()? > 0 {
                o.name = Some(self.r.text()?);
            }
            if self.int()? > 0 {
                o.monst = Some(Box::new(self.restmon()?));
            }
            if self.int()? > 0 {
                self.r.chars()?;
            }
            self.int()?;
        }
        Ok(o)
    }

    fn restmonchn(&mut self) -> Result<Vec<VMon>, ImportError> {
        let mut chain = Vec::new();
        loop {
            if self.int()? == -1 {
                return Ok(chain);
            }
            let mut m = self.restmon()?;
            if m.rec.flag("minvent") {
                m.inventory = self.restobjchn()?;
            }
            chain.push(m);
        }
    }

    fn restmon(&mut self) -> Result<VMon, ImportError> {
        let rec = self.rec("monst")?;
        let mut m = VMon { rec, ..Default::default() };
        if m.rec.flag("mextra") {
            if self.int()? > 0 {
                m.name = Some(self.r.text()?);
            }
            let extra = |me: &mut Self, ty: &str| -> Result<Option<Record>, ImportError> {
                if me.int()? > 0 {
                    me.rec(ty).map(Some)
                } else {
                    Ok(None)
                }
            };
            m.egd = extra(self, "egd")?;
            m.epri = extra(self, "epri")?;
            m.eshk = extra(self, "eshk")?;
            m.emin = extra(self, "emin")?;
            m.edog = extra(self, "edog")?;
            m.ebones = extra(self, "ebones")?;
            self.int()?;
        }
        Ok(m)
    }

    // ----- levels -----

    fn restcemetery(&mut self) -> Result<(), ImportError> {
        if self.int()? == 0 {
            while self.rec("cemetery")?.flag("next") {}
        }
        Ok(())
    }

    fn timers(&mut self, global: bool) -> Result<Vec<Record>, ImportError> {
        if global {
            self.int()?;
        }
        let n = self.int()?;
        self.recs("fe", n)
    }

    fn rest_room(&mut self) -> Result<VRoom, ImportError> {
        let rec = self.rec("mkroom")?;
        let n = rec.n("nsubrooms");
        let subrooms = (0..n.max(0)).map(|_| self.rest_room()).collect::<Result<_, _>>()?;
        Ok(VRoom { rec, subrooms })
    }

    fn getlev(&mut self) -> Result<VLevel, ImportError> {
        let mut lev = VLevel::default();
        self.int()?; // hackpid
        lev.dlvl = self.int()?;
        self.restcemetery()?;
        lev.locations = self.recs("rm", (COLNO * ROWNO) as i64)?;
        lev.lastseentyp = (0..COLNO * ROWNO).map(|_| self.int()).collect::<Result<_, _>>()?;
        self.int()?; // omoves
        loop {
            if self.int()? == -1 {
                break;
            }
            lev.stairs.push(self.rec("stairway")?);
        }
        lev.updest = self.rec("dest_area")?;
        lev.dndest = self.rec("dest_area")?;
        lev.flags = self.rec("levelflags")?;
        let n = self.int()?;
        lev.doors = self.recs("nhcoord", n)?;
        let n = self.int()?;
        lev.rooms = (0..n.max(0)).map(|_| self.rest_room()).collect::<Result<_, _>>()?;
        lev.timers = self.timers(false)?;
        let n = self.int()?;
        lev.lights = self.recs("ls_t", n)?;
        lev.monsters = self.restmonchn()?;
        lev.worms = vec![Vec::new()];
        for _ in 1..MAX_NUM_WORMS {
            let n = self.int()?;
            let segs = (0..n.max(0)).map(|_| Ok((self.r.short16()?, self.r.short16()?))).collect::<Result<_, ImportError>>()?;
            lev.worms.push(segs);
        }
        for _ in 0..MAX_NUM_WORMS {
            self.int()?; // wgrowtime
        }
        loop {
            let t = self.rec("trap")?;
            if t.n("tx") == 0 {
                break;
            }
            lev.traps.push(t);
        }
        lev.objects = self.restobjchn()?;
        lev.buried = self.restobjchn()?;
        lev.bill_objects = self.restobjchn()?;
        loop {
            if self.int()? == 0 {
                break;
            }
            let rec = self.rec("engr")?;
            let text = [self.r.text()?, self.r.text()?, self.r.text()?];
            lev.engravings.push(VEngraving { rec, text });
        }
        let n = self.int()?;
        lev.damage = self.recs("damage", n)?;
        self.rest_regions()?;
        if self.int()? != 0 {
            let n = self.int()?;
            for _ in 0..4 {
                self.int()?;
            }
            lev.bubbles = self.recs("bubble", n)?;
        }
        let n = self.int()?;
        for _ in 0..n.max(0) {
            lev.exclusions.push([self.r.short16()?, self.r.short16()?, self.r.short16()?, self.r.short16()?, self.r.short16()?]);
        }
        let utcnt = self.int()?;
        self.int()?; // utpnt
        self.recs("nhcoord", utcnt)?;
        Ok(lev)
    }

    /// Gas clouds and other regions are read past; the engine makes its
    /// own as effects happen.
    fn rest_regions(&mut self) -> Result<(), ImportError> {
        self.int()?; // tmstamp
        let n = self.int()?;
        for _ in 0..n.max(0) {
            self.rec("nhrect")?;
            let nrects = self.int()?;
            self.recs("nhrect", nrects)?;
            self.r.boolean()?;
            self.int()?;
            for _ in 0..2 {
                if self.int()? > 0 {
                    self.r.chars()?;
                }
            }
            self.int()?; // ttl
            for _ in 0..6 {
                self.int()?;
            }
            self.int()?; // player_flags
            let n_monst = self.int()?;
            for _ in 0..n_monst.max(0) {
                self.int()?;
            }
            self.r.boolean()?;
            self.int()?; // glyph
            for _ in 0..6 {
                self.int()?; // arg
            }
        }
        Ok(())
    }

    // ----- game state -----

    fn restgamestate(&mut self) -> Result<VGameState, ImportError> {
        let mut s = VGameState::default();
        self.int()?; // uid
        self.r.chars()?; // nhuuid
        s.moves = self.int()?;
        s.context = self.rec("context_info")?;
        s.flags = self.rec("flag")?;
        self.int()?; // wreserve
        self.int()?; // wtreserved
        s.you = self.rec("you")?;
        s.ubirthday = self.r.text()?;
        self.int()?; // realtime
        self.r.chars()?; // start_timing
        loop {
            let k = self.rec("kinfo")?;
            let more = k.flag("next");
            s.killers.push(k);
            if !more {
                break;
            }
        }
        s.timers = self.timers(true)?;
        let n = self.int()?;
        self.recs("ls_t", n)?;
        s.invent = self.restobjchn()?;
        s.ball_chain = self.restobjchn()?;
        s.migrating_objects = self.restobjchn()?;
        s.migrating_monsters = self.restmonchn()?;
        s.mvitals = self.recs("mvitals", self.c.nummons as i64)?;
        self.restore_dungeon(&mut s)?;
        let n = self.int()?;
        s.special_levels = self.recs("s_level", n)?;
        s.quest_status = self.rec("q_score")?;
        s.spells = self.recs("spell", self.c.maxspell as i64 + 1)?;
        s.artifacts = self.recs("arti_info", self.c.nartifacts as i64 + 1)?;
        for _ in 0..self.c.nartifacts {
            self.int()?; // artidisco
        }
        let oracles = self.int()?;
        for _ in 0..oracles.max(0) {
            self.int()?;
        }
        s.pl_character = self.r.text()?;
        s.pl_fruit = self.r.text()?;
        loop {
            let f = self.rec("fruit")?;
            if f.n("fid") == 0 {
                break;
            }
            s.fruits.push(f);
        }
        for _ in 0..MAXOCLASSES + 2 {
            self.int()?; // bases
        }
        s.disco = (0..self.c.num_objects).map(|_| self.int()).collect::<Result<_, _>>()?;
        s.objects = self.recs("objclass", self.c.num_objects as i64)?;
        for i in 0..self.c.num_objects {
            if s.objects[i].flag("oc_uname") {
                self.int()?;
                s.called.push((i, self.r.text()?));
            }
        }
        loop {
            if self.int()? == -1 {
                break;
            }
            s.messages.push(self.r.text()?);
        }
        loop {
            if self.int()? == -1 {
                break;
            }
            s.gamelog.push(self.r.text()?);
            self.rec("gamelog_line")?;
        }
        self.int()?;
        self.r.chars()?; // Lua state
        Ok(s)
    }

    fn restore_dungeon(&mut self, s: &mut VGameState) -> Result<(), ImportError> {
        let n = self.int()?;
        s.dungeons = self.recs("dungeon", n)?;
        self.rec("dgn_topology")?;
        s.tune = self.r.text()?;
        let n = self.int()?;
        s.branches = self.recs("branch", n)?;
        let n = self.int()?;
        s.level_info = self.recs("linfo", n)?;
        self.rec("nhcoord")?; // inv_pos
        let n = self.int()?;
        for _ in 0..n.max(0) {
            self.int()?; // branch index
            self.rec("d_level")?;
            self.rec("mapseen_feat")?;
            self.rec("mapseen_flags")?;
            if self.int()? > 0 {
                self.r.chars()?;
            }
            self.recs("mapseen_rooms", 82)?;
            self.restcemetery()?;
        }
        Ok(())
    }
}
