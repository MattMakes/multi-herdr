use super::super::graph::LinkType;
use super::super::schema::Category;

pub(super) const K1: f64 = 1.2;
pub(super) const B: f64 = 0.75;

pub(super) const SKILL_ID_WEIGHT: f64 = 3.0;
pub(super) const TRIGGER_PHRASE_WEIGHT: f64 = 2.0;
pub(super) const TOPIC_TRIGGER_WEIGHT: f64 = 2.0;
pub(super) const SKILL_TEXT_WEIGHT: f64 = 1.0;

pub(super) const SYNONYM_DISCOUNT: f64 = 0.5;
pub(super) const QUERY_SHARE_EXPONENT: f64 = 0.7;
pub(super) const DOMAIN_MIN_SKILLS: usize = 4;
pub(super) const UNNAMED_DOMAIN_FACTOR: f64 = 0.5;
pub(super) const UNDAMPED_CATEGORIES: [Category; 5] = [
    Category::General,
    Category::Fleet,
    Category::Backend,
    Category::Web,
    Category::Rust,
];

pub(super) const TEAMMATE_NAME_WEIGHT: f64 = 3.0;
pub(super) const BRIEF_DESCRIPTION_WEIGHT: f64 = 2.0;
pub(super) const TEAMMATE_LINK_TEXT_WEIGHT: f64 = 1.0;
pub(super) const PERSONA_TEXT_WEIGHT: f64 = 1.0;

pub(super) const USED_SKILL_TEXT_WEIGHT: f64 = 0.25;

pub(super) const PERSONA_SCALE: f64 = 0.5;
pub(super) const PROJECT_BOOST: f64 = 5.0;
pub(super) const TEAMMATE_TEXT_WEIGHT: f64 = 1.0;
pub(super) const TEAMMATE_LINKS: usize = 3;
pub(super) const WHEN_MATCHED: f64 = 1.5;
pub(super) const WHEN_UNMATCHED: f64 = 0.5;

pub(super) const DAMPING: f64 = 0.5;
pub(super) const REVERSE_DEPENDS_ON: f64 = 0.5;

pub(super) fn link_weight(link_type: LinkType) -> f64 {
    match link_type {
        LinkType::Expects => 1.0,
        LinkType::InPhase => 0.8,
        LinkType::Conditional => 0.6,
        LinkType::MayUse => 0.4,
        LinkType::BodyRef => 0.2,
        LinkType::Blocks => 0.0,
    }
}

pub(super) const ELIGIBLE_IDENTITY_WORDS: usize = 2;
pub(super) const FALLBACKS: usize = 3;
pub(super) const START_TOGETHER_SHARE: f64 = 0.6;
pub(super) const START_TOGETHER_LIMIT: usize = 4;
