use serde::Serialize;

use crate::planner::KnownSkill;

const PRACTICE_POINTS_PER_SKILL: usize = 4;
const MINIMUM_PEERS: usize = 5;
const TIERS: [(&str, usize); 6] = [
    ("Common", 0),
    ("Uncommon", 6),
    ("Rare", 15),
    ("Epic", 30),
    ("Legendary", 50),
    ("Mythic", 75),
];

#[derive(Clone, Copy, Debug)]
pub struct RankScore {
    practice_points: usize,
    skill_points: usize,
}

impl RankScore {
    pub fn new(distinct_completed_count: usize, known_skills: &[KnownSkill]) -> Self {
        Self {
            practice_points: distinct_completed_count * PRACTICE_POINTS_PER_SKILL,
            skill_points: known_skills
                .iter()
                .map(|skill| usize::from(skill.level))
                .sum(),
        }
    }

    pub fn points(self) -> usize {
        self.practice_points + self.skill_points
    }
}

#[derive(Debug, Serialize)]
pub struct Rank {
    pub tier: &'static str,
    pub points: usize,
    pub practice_points: usize,
    pub skill_points: usize,
    pub next_tier: Option<&'static str>,
    pub next_at: Option<usize>,
    pub peer_count: usize,
    pub ahead_percent: Option<usize>,
}

impl Rank {
    pub fn calculate(score: RankScore, peer_scores: impl IntoIterator<Item = usize>) -> Self {
        let points = score.points();
        let tier_index = TIERS
            .iter()
            .rposition(|&(_, threshold)| points >= threshold)
            .unwrap_or(0);
        let next = TIERS.get(tier_index + 1);
        let mut peer_count = 0;
        let mut lower_count = 0;
        for peer_score in peer_scores {
            peer_count += 1;
            lower_count += usize::from(peer_score < points);
        }
        let ahead_percent = (peer_count >= MINIMUM_PEERS)
            .then(|| ((lower_count as u128 * 100) / peer_count as u128) as usize);

        Self {
            tier: TIERS[tier_index].0,
            points,
            practice_points: score.practice_points,
            skill_points: score.skill_points,
            next_tier: next.map(|&(name, _)| name),
            next_at: next.map(|&(_, threshold)| threshold),
            peer_count,
            ahead_percent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combines_completed_practice_with_recorded_levels() {
        let skills = [
            KnownSkill { id: 1, level: 1 },
            KnownSkill { id: 2, level: 2 },
            KnownSkill { id: 3, level: 3 },
        ];
        let rank = Rank::calculate(RankScore::new(3, &skills), []);
        assert_eq!(rank.practice_points, 12);
        assert_eq!(rank.skill_points, 6);
        assert_eq!(rank.points, 18);
        assert_eq!(rank.tier, "Rare");
    }

    #[test]
    fn progresses_at_inclusive_thresholds() {
        for (points, tier, next_tier, next_at) in [
            (0, "Common", Some("Uncommon"), Some(6)),
            (5, "Common", Some("Uncommon"), Some(6)),
            (6, "Uncommon", Some("Rare"), Some(15)),
            (14, "Uncommon", Some("Rare"), Some(15)),
            (15, "Rare", Some("Epic"), Some(30)),
            (29, "Rare", Some("Epic"), Some(30)),
            (30, "Epic", Some("Legendary"), Some(50)),
            (49, "Epic", Some("Legendary"), Some(50)),
            (50, "Legendary", Some("Mythic"), Some(75)),
            (74, "Legendary", Some("Mythic"), Some(75)),
            (75, "Mythic", None, None),
            (80, "Mythic", None, None),
        ] {
            let score = RankScore {
                practice_points: points,
                skill_points: 0,
            };
            let rank = Rank::calculate(score, []);
            assert_eq!(
                (rank.tier, rank.next_tier, rank.next_at),
                (tier, next_tier, next_at)
            );
        }
    }

    #[test]
    fn compares_only_with_sized_cohorts_and_keeps_ties_in_denominator() {
        let score = RankScore::new(2, &[]);
        let small = Rank::calculate(score, [0, 2, 3, 4]);
        assert_eq!((small.peer_count, small.ahead_percent), (4, None));
        let exactly_five = Rank::calculate(score, [1, 8, 8, 9, 11]);
        assert_eq!(
            (exactly_five.peer_count, exactly_five.ahead_percent),
            (5, Some(20))
        );
        let rounded = Rank::calculate(score, [0, 1, 8, 8, 9, 10]);
        assert_eq!((rounded.peer_count, rounded.ahead_percent), (6, Some(33)));
        assert_eq!(Rank::calculate(score, [8; 5]).ahead_percent, Some(0));
        assert_eq!(Rank::calculate(score, [7; 5]).ahead_percent, Some(100));
    }
}
