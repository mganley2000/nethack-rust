//! Weapon and spell skills: starting levels, practice, `#enhance`, and
//! what skill changes in combat and casting.

use super::*;
use crate::command::{PromptKind, TurnState};
use crate::skills::{BASIC, EXPERT, RESTRICTED, SKILLED, UNSKILLED};

/// The skill of the hero's starting weapon (a Valkyrie's spear).
fn weapon_skill(g: &Game) -> String {
    g.weapon_skill(g.w.hero.equipment.weapon).expect("a wielded weapon")
}

#[test]
fn roles_start_with_their_skill_table() {
    let (g, _) = new_game(3, "Valkyrie", false);
    let ws = weapon_skill(&g);
    let sk = &g.w.hero.skills;
    assert_eq!(sk.slots, 2);
    assert_eq!(sk.level(&ws), BASIC, "starting weapon");
    assert_eq!(sk.table[&ws].advance, 20, "Basic starts with Unskilled's practice");
    let role = &g.cat.roles[g.w.hero.role];
    let restricted = crate::skills::SKILLS.iter().find(|(s, _)| !role.skills.iter().any(|(r, _)| r == s)).expect("a restricted skill").0;
    assert_eq!(sk.level(restricted), RESTRICTED);
    let unskilled = role.skills.iter().find(|(s, _)| sk.level(s) == UNSKILLED).expect("an unskilled skill");
    assert!(unskilled.1 >= BASIC);
    assert_eq!(sk.table["P_LONG_SWORD"].max, EXPERT);

    let (w, _) = new_game(3, "Wizard", false);
    assert_eq!(w.w.hero.skills.level("P_ATTACK_SPELL"), BASIC);
    assert_eq!(w.w.hero.skills.level("P_ENCHANTMENT_SPELL"), BASIC);
    let (s, _) = new_game(3, "Samurai", false);
    assert_eq!(s.w.hero.skills.level("P_BARE_HANDED_COMBAT"), BASIC, "martial artists know their hands");
    let (k, _) = new_game(3, "Knight", false);
    assert_eq!(k.w.hero.skills.level("P_RIDING"), BASIC, "knights start with a pony");
}

#[test]
fn practice_then_enhance() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let out = submit(&mut g, Command::Enhance(None));
    assert!(said(&out, "Current skills:"), "nothing to advance yet: {:?}", messages(&out));
    assert!(messages(&out).iter().any(|m| m.contains("spear [Basic]")), "{:?}", messages(&out));
    assert!(matches!(out.state, TurnState::Idle));

    g.w.hero.skills.table.get_mut("P_SPEAR").unwrap().advance = 79;
    g.use_skill("P_SPEAR", 1);
    assert!(g.events.iter().any(|e| matches!(e, GameEvent::Message(m) if m == "You feel more confident in your weapon skills.")));

    let turn = g.w.turn;
    let out = submit(&mut g, Command::Enhance(None));
    let TurnState::NeedChoice(p) = &out.state else { panic!("expected a menu: {:?}", out.state) };
    let PromptKind::Menu { options, .. } = &p.kind else { panic!("menu") };
    assert_eq!(options.len(), 1);
    assert_eq!(options[0].label, "spear [Basic]");
    let out = choose(&mut g, Choice::Index(options[0].index)).unwrap();
    assert!(said(&out, "You are now more skilled in spear."), "{:?}", messages(&out));
    assert_eq!(g.w.hero.skills.level("P_SPEAR"), SKILLED);
    assert_eq!(g.w.hero.skills.slots, 0, "Basic to Skilled costs two slots");
    assert_eq!(g.w.turn, turn, "#enhance takes no time");

    g.w.hero.xlevel = 2;
    g.lose_level(None);
    assert_eq!(g.w.hero.skills.level("P_SPEAR"), BASIC, "losing a level undoes the newest advance");
    assert_eq!(g.w.hero.skills.slots, 1, "and refunds what it cost less the lost slot");
}

#[test]
fn skill_changes_to_hit_and_damage() {
    let (mut g, _) = new_game(3, "Valkyrie", false);
    let ws = weapon_skill(&g);
    let wep = g.w.hero.equipment.weapon;
    assert_eq!((g.weapon_hit_bonus(wep), g.weapon_dam_bonus(wep)), (0, 0));
    g.w.hero.skills.table.get_mut(&ws).unwrap().level = UNSKILLED;
    assert_eq!((g.weapon_hit_bonus(wep), g.weapon_dam_bonus(wep)), (-4, -2));
    g.w.hero.skills.table.get_mut(&ws).unwrap().level = EXPERT;
    assert_eq!((g.weapon_hit_bonus(wep), g.weapon_dam_bonus(wep)), (3, 2));

    let (s, _) = new_game(3, "Samurai", false);
    assert_eq!((s.weapon_hit_bonus(None), s.weapon_dam_bonus(None)), (3, 3), "basic martial arts");
}

#[test]
fn spell_skill_changes_success() {
    let (mut g, _) = new_game(3, "Wizard", false);
    *g.w.hero.attr_mut(nethack_content::Attribute::Int) = 10;
    g.w.hero.skills.table.get_mut("P_ATTACK_SPELL").unwrap().level = UNSKILLED;
    let low = g.spell_success(0);
    g.w.hero.skills.table.get_mut("P_ATTACK_SPELL").unwrap().level = EXPERT;
    let high = g.spell_success(0);
    assert!(low < high, "unskilled {low}% vs expert {high}%");
}

#[test]
fn spell_protection_fades() {
    let (mut g, _) = new_game(3, "Valkyrie", false);
    let h = &mut g.w.hero;
    h.protection = 2;
    h.spell_prot_interval = 10;
    h.spell_prot_time = 1;
    g.timeout_tick();
    assert_eq!(g.w.hero.protection, 1);
    assert!(g.events.iter().any(|e| matches!(e, GameEvent::Message(m) if m == "The golden haze around you becomes less dense.")));
    for _ in 0..10 {
        g.timeout_tick();
    }
    assert_eq!(g.w.hero.protection, 0);
    assert!(g.events.iter().any(|e| matches!(e, GameEvent::Message(m) if m == "The golden haze around you disappears.")));
}

#[test]
fn hits_train_the_weapon() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let ws = weapon_skill(&g);
    let k = g.cat.monster_id("NEWT").expect("newt");
    let before = g.w.hero.skills.table[&ws].advance;
    for _ in 0..30 {
        if g.monster_at(at(3, 1)).is_none() {
            let opts = crate::gen::MakeOpts { peaceful: Some(false), asleep: Some(true), no_items: true, group: false, no_wait: true };
            g.make_monster(k, at(3, 1), opts);
        }
        submit(&mut g, Command::Fight(crate::geom::Dir::E));
        g.w.hero.hp = g.w.hero.hpmax;
    }
    assert!(g.w.hero.skills.table[&ws].advance > before);
}
