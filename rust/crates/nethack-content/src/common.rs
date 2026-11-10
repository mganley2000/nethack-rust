use crate::c_enum;

c_enum! {
    /// Display colors from `include/color.h`.
    pub enum Color {
        Black = "CLR_BLACK",
        Red = "CLR_RED",
        Green = "CLR_GREEN",
        Brown = "CLR_BROWN",
        Blue = "CLR_BLUE",
        Magenta = "CLR_MAGENTA",
        Cyan = "CLR_CYAN",
        Gray = "CLR_GRAY",
        NoColor = "NO_COLOR",
        Orange = "CLR_ORANGE",
        BrightGreen = "CLR_BRIGHT_GREEN",
        Yellow = "CLR_YELLOW",
        BrightBlue = "CLR_BRIGHT_BLUE",
        BrightMagenta = "CLR_BRIGHT_MAGENTA",
        BrightCyan = "CLR_BRIGHT_CYAN",
        White = "CLR_WHITE",
    }
}

impl Color {
    /// Index used by `include/color.h` (`CLR_BLACK` is 0).
    pub fn from_index(i: i64) -> Option<Color> {
        Color::ALL.get(usize::try_from(i).ok()?).copied()
    }
}

c_enum! {
    /// Intrinsic and extrinsic properties from `include/prop.h`.
    pub enum Property {
        FireRes = "FIRE_RES",
        ColdRes = "COLD_RES",
        SleepRes = "SLEEP_RES",
        DisintRes = "DISINT_RES",
        ShockRes = "SHOCK_RES",
        PoisonRes = "POISON_RES",
        AcidRes = "ACID_RES",
        StoneRes = "STONE_RES",
        DrainRes = "DRAIN_RES",
        SickRes = "SICK_RES",
        Invulnerable = "INVULNERABLE",
        Antimagic = "ANTIMAGIC",
        Stunned = "STUNNED",
        Confusion = "CONFUSION",
        Blinded = "BLINDED",
        Deaf = "DEAF",
        Sick = "SICK",
        Stoned = "STONED",
        Strangled = "STRANGLED",
        Vomiting = "VOMITING",
        Glib = "GLIB",
        Slimed = "SLIMED",
        Halluc = "HALLUC",
        HallucRes = "HALLUC_RES",
        Fumbling = "FUMBLING",
        WoundedLegs = "WOUNDED_LEGS",
        Sleepy = "SLEEPY",
        Hunger = "HUNGER",
        SeeInvis = "SEE_INVIS",
        Telepat = "TELEPAT",
        Warning = "WARNING",
        WarnOfMon = "WARN_OF_MON",
        WarnUndead = "WARN_UNDEAD",
        Searching = "SEARCHING",
        Clairvoyant = "CLAIRVOYANT",
        Infravision = "INFRAVISION",
        DetectMonsters = "DETECT_MONSTERS",
        BlndRes = "BLND_RES",
        Adorned = "ADORNED",
        Invis = "INVIS",
        Displaced = "DISPLACED",
        Stealth = "STEALTH",
        AggravateMonster = "AGGRAVATE_MONSTER",
        Conflict = "CONFLICT",
        Jumping = "JUMPING",
        Teleport = "TELEPORT",
        TeleportControl = "TELEPORT_CONTROL",
        Levitation = "LEVITATION",
        Flying = "FLYING",
        Wwalking = "WWALKING",
        Swimming = "SWIMMING",
        MagicalBreathing = "MAGICAL_BREATHING",
        PassesWalls = "PASSES_WALLS",
        SlowDigestion = "SLOW_DIGESTION",
        HalfSpdam = "HALF_SPDAM",
        HalfPhdam = "HALF_PHDAM",
        Regeneration = "REGENERATION",
        EnergyRegeneration = "ENERGY_REGENERATION",
        Protection = "PROTECTION",
        ProtFromShapeChangers = "PROT_FROM_SHAPE_CHANGERS",
        Polymorph = "POLYMORPH",
        PolymorphControl = "POLYMORPH_CONTROL",
        Unchanging = "UNCHANGING",
        Fast = "FAST",
        Reflecting = "REFLECTING",
        FreeAction = "FREE_ACTION",
        FixedAbil = "FIXED_ABIL",
        Lifesaved = "LIFESAVED",
    }
}

c_enum! {
    /// Character attributes from `include/attrib.h`, in C order.
    pub enum Attribute {
        Str = "A_STR",
        Int = "A_INT",
        Wis = "A_WIS",
        Dex = "A_DEX",
        Con = "A_CON",
        Cha = "A_CHA",
    }
}
