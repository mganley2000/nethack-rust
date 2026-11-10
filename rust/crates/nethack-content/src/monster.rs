//! Monster species (`include/monsters.h`, `include/monflag.h`,
//! `include/monattk.h`).

use serde::{Deserialize, Serialize};

use crate::c_enum;
use crate::common::Color;

c_enum! {
    /// Monster display classes from `include/defsym.h`.
    pub enum MonsterClass {
        Ant = "S_ANT", Blob = "S_BLOB", Cockatrice = "S_COCKATRICE", Dog = "S_DOG",
        Eye = "S_EYE", Feline = "S_FELINE", Gremlin = "S_GREMLIN", Humanoid = "S_HUMANOID",
        Imp = "S_IMP", Jelly = "S_JELLY", Kobold = "S_KOBOLD", Leprechaun = "S_LEPRECHAUN",
        Mimic = "S_MIMIC", Nymph = "S_NYMPH", Orc = "S_ORC", Piercer = "S_PIERCER",
        Quadruped = "S_QUADRUPED", Rodent = "S_RODENT", Spider = "S_SPIDER",
        Trapper = "S_TRAPPER", Unicorn = "S_UNICORN", Vortex = "S_VORTEX", Worm = "S_WORM",
        Xan = "S_XAN", Light = "S_LIGHT", Zruty = "S_ZRUTY", Angel = "S_ANGEL", Bat = "S_BAT",
        Centaur = "S_CENTAUR", Dragon = "S_DRAGON", Elemental = "S_ELEMENTAL",
        Fungus = "S_FUNGUS", Gnome = "S_GNOME", Giant = "S_GIANT", Invisible = "S_invisible",
        Jabberwock = "S_JABBERWOCK", Kop = "S_KOP", Lich = "S_LICH", Mummy = "S_MUMMY",
        Naga = "S_NAGA", Ogre = "S_OGRE", Pudding = "S_PUDDING", Quantmech = "S_QUANTMECH",
        Rustmonst = "S_RUSTMONST", Snake = "S_SNAKE", Troll = "S_TROLL", Umber = "S_UMBER",
        Vampire = "S_VAMPIRE", Wraith = "S_WRAITH", Xorn = "S_XORN", Yeti = "S_YETI",
        Zombie = "S_ZOMBIE", Human = "S_HUMAN", Ghost = "S_GHOST", Golem = "S_GOLEM",
        Demon = "S_DEMON", Eel = "S_EEL", Lizard = "S_LIZARD", WormTail = "S_WORM_TAIL",
        MimicDef = "S_MIMIC_DEF",
    }
}

impl MonsterClass {
    /// Default map symbol (`MONSYM` in `include/defsym.h`).
    pub fn symbol(self) -> char {
        const SYMS: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ@ '&;:~]";
        SYMS.chars().nth(self as usize).unwrap_or('?')
    }

    pub fn from_symbol(c: char) -> Option<MonsterClass> {
        MonsterClass::ALL.iter().copied().find(|m| m.symbol() == c && c != ' ')
    }
}

c_enum! {
    /// Attack forms (`AT_*`).
    pub enum AttackType {
        None = "AT_NONE", Claw = "AT_CLAW", Bite = "AT_BITE", Kick = "AT_KICK",
        Butt = "AT_BUTT", Touch = "AT_TUCH", Sting = "AT_STNG", Hug = "AT_HUGS",
        Spit = "AT_SPIT", Engulf = "AT_ENGL", Breath = "AT_BREA", Explode = "AT_EXPL",
        Boom = "AT_BOOM", Gaze = "AT_GAZE", Tentacle = "AT_TENT", Weapon = "AT_WEAP",
        Magic = "AT_MAGC",
    }
}

c_enum! {
    /// Damage types (`AD_*`).
    pub enum DamageType {
        Phys = "AD_PHYS", MagicMissile = "AD_MAGM", Fire = "AD_FIRE", Cold = "AD_COLD",
        Sleep = "AD_SLEE", Disintegrate = "AD_DISN", Elec = "AD_ELEC", DrainStr = "AD_DRST",
        Acid = "AD_ACID", Spc1 = "AD_SPC1", Spc2 = "AD_SPC2", Blind = "AD_BLND",
        Stun = "AD_STUN", Slow = "AD_SLOW", Paralyze = "AD_PLYS", DrainLife = "AD_DRLI",
        DrainEnergy = "AD_DREN", Legs = "AD_LEGS", Stone = "AD_STON", Stick = "AD_STCK",
        StealGold = "AD_SGLD", StealItem = "AD_SITM", Seduce = "AD_SEDU",
        Teleport = "AD_TLPT", Rust = "AD_RUST", Confuse = "AD_CONF", Digest = "AD_DGST",
        Heal = "AD_HEAL", Wrap = "AD_WRAP", Lycanthropy = "AD_WERE", DrainDex = "AD_DRDX",
        DrainCon = "AD_DRCO", DrainInt = "AD_DRIN", Disease = "AD_DISE", Decay = "AD_DCAY",
        SuccubusSeduce = "AD_SSEX", Hallucinate = "AD_HALU", Death = "AD_DETH",
        Pestilence = "AD_PEST", Famine = "AD_FAMN", Slime = "AD_SLIM",
        Disenchant = "AD_ENCH", Corrode = "AD_CORR", Polymorph = "AD_POLY",
        ClericSpell = "AD_CLRC", MageSpell = "AD_SPEL", RandomBreath = "AD_RBRE",
        StealAmulet = "AD_SAMU", Curse = "AD_CURS",
    }
}

c_enum! {
    /// Physical size (`MZ_*`).
    pub enum Size {
        Tiny = "MZ_TINY", Small = "MZ_SMALL", Medium = "MZ_MEDIUM", Large = "MZ_LARGE",
        Huge = "MZ_HUGE", Gigantic = "MZ_GIGANTIC",
    }
}

c_enum! {
    /// Resistances (`MR_*` and `MR2_*`).
    pub enum Resist {
        Fire = "MR_FIRE", Cold = "MR_COLD", Sleep = "MR_SLEEP", Disint = "MR_DISINT",
        Elec = "MR_ELEC", Poison = "MR_POISON", Acid = "MR_ACID", Stone = "MR_STONE",
        SeeInvis = "MR2_SEE_INVIS", Levitate = "MR2_LEVITATE", WaterWalk = "MR2_WATERWALK",
        MagBreath = "MR2_MAGBREATH", Displaced = "MR2_DISPLACED", Strength = "MR2_STRENGTH",
        Fumbling = "MR2_FUMBLING",
    }
}

c_enum! {
    /// Generation flags (`G_*`), excluding the frequency bits.
    pub enum GenFlag {
        Unique = "G_UNIQ", NoHell = "G_NOHELL", Hell = "G_HELL", NoGen = "G_NOGEN",
        SmallGroup = "G_SGROUP", LargeGroup = "G_LGROUP", Genocidable = "G_GENO",
        NoCorpse = "G_NOCORPSE",
    }
}

c_enum! {
    /// Species flags (`M1_*`, `M2_*`, `M3_*`). Composite C masks such as
    /// `M1_NOLIMBS` and `M1_OMNIVORE` are stored as their component bits.
    pub enum MonFlag {
        Fly = "M1_FLY", Swim = "M1_SWIM", Amorphous = "M1_AMORPHOUS", WallWalk = "M1_WALLWALK",
        Cling = "M1_CLING", Tunnel = "M1_TUNNEL", NeedPick = "M1_NEEDPICK",
        Conceal = "M1_CONCEAL", Hide = "M1_HIDE", Amphibious = "M1_AMPHIBIOUS",
        Breathless = "M1_BREATHLESS", NoTake = "M1_NOTAKE", NoEyes = "M1_NOEYES",
        NoHands = "M1_NOHANDS", NoLimbs = "M1_NOLIMBS", NoHead = "M1_NOHEAD",
        Mindless = "M1_MINDLESS", Humanoid = "M1_HUMANOID", Animal = "M1_ANIMAL",
        Slithy = "M1_SLITHY", Unsolid = "M1_UNSOLID", ThickHide = "M1_THICK_HIDE",
        Oviparous = "M1_OVIPAROUS", Regen = "M1_REGEN", SeeInvis = "M1_SEE_INVIS",
        Tport = "M1_TPORT", TportCntrl = "M1_TPORT_CNTRL", Acid = "M1_ACID",
        Poisonous = "M1_POIS", Carnivore = "M1_CARNIVORE", Herbivore = "M1_HERBIVORE",
        Metallivore = "M1_METALLIVORE",
        NoPoly = "M2_NOPOLY", Undead = "M2_UNDEAD", Were = "M2_WERE", Human = "M2_HUMAN",
        Elf = "M2_ELF", Dwarf = "M2_DWARF", Gnome = "M2_GNOME", Orc = "M2_ORC",
        Demon = "M2_DEMON", Merc = "M2_MERC", Lord = "M2_LORD", Prince = "M2_PRINCE",
        Minion = "M2_MINION", Giant = "M2_GIANT", Shapeshifter = "M2_SHAPESHIFTER",
        Male = "M2_MALE", Female = "M2_FEMALE", Neuter = "M2_NEUTER", Pname = "M2_PNAME",
        Hostile = "M2_HOSTILE", Peaceful = "M2_PEACEFUL", Domestic = "M2_DOMESTIC",
        Wander = "M2_WANDER", Stalk = "M2_STALK", Nasty = "M2_NASTY", Strong = "M2_STRONG",
        RockThrow = "M2_ROCKTHROW", Greedy = "M2_GREEDY", Jewels = "M2_JEWELS",
        Collect = "M2_COLLECT", Magic = "M2_MAGIC",
        WantsAmulet = "M3_WANTSAMUL", WantsBell = "M3_WANTSBELL", WantsBook = "M3_WANTSBOOK",
        WantsCandelabrum = "M3_WANTSCAND", WantsArtifact = "M3_WANTSARTI",
        WaitForYou = "M3_WAITFORU", Close = "M3_CLOSE", Infravision = "M3_INFRAVISION",
        Infravisible = "M3_INFRAVISIBLE", Displaces = "M3_DISPLACES",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attack {
    pub at: AttackType,
    pub ad: DamageType,
    pub dice: u8,
    pub sides: u8,
}

/// One entry of `mons[]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonsterDef {
    /// C enum name without the `PM_` prefix (`GIANT_ANT`).
    pub id: String,
    /// Common (gender-neutral) name.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub male_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub female_name: Option<String>,
    pub class: MonsterClass,
    pub level: i32,
    pub speed: i32,
    pub ac: i32,
    pub mr: i32,
    pub alignment: i32,
    pub generation: Vec<GenFlag>,
    pub frequency: u8,
    pub attacks: Vec<Attack>,
    pub weight: u32,
    pub nutrition: u32,
    /// `MS_*` sound name.
    pub sound: String,
    pub size: Size,
    pub resists: Vec<Resist>,
    pub conveys: Vec<Resist>,
    pub flags: Vec<MonFlag>,
    pub difficulty: i32,
    pub color: Color,
}

impl MonsterDef {
    pub fn has(&self, f: MonFlag) -> bool {
        self.flags.contains(&f)
    }

    pub fn resists(&self, r: Resist) -> bool {
        self.resists.contains(&r)
    }

    pub fn generated(&self, g: GenFlag) -> bool {
        self.generation.contains(&g)
    }

    pub fn attack(&self, at: AttackType) -> Option<&Attack> {
        self.attacks.iter().find(|a| a.at == at)
    }

    pub fn symbol(&self) -> char {
        self.class.symbol()
    }
}
