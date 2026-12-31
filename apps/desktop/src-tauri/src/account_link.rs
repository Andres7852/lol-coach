use crate::lcu::LcuSummoner;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedAccountRef {
    pub puuid: String,
    pub riot_id: String,
    pub region: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "state")]
pub enum ActiveAccountState {
    VerifiedLcu {
        puuid: String,
        riot_id: String,
        profile_icon_id: i64,
        summoner_level: i64,
    },
    LinkedRiotId {
        puuid: String,
        riot_id: String,
        region: String,
    },
    Mismatch {
        lcu: LcuSummoner,
        saved: SavedAccountRef,
    },
    Unlinked,
}

/// Resolves the active account using LCU (live logged-in client) as primary source
/// and saved Riot ID (`account-v1`) as fallback when the client is closed.
/// Never overwrites or destroys the saved account when a different account (smurf) is detected.
pub fn resolve_active_account(
    lcu: Option<LcuSummoner>,
    saved: Option<SavedAccountRef>,
) -> ActiveAccountState {
    match (lcu, saved) {
        (Some(live), Some(saved_acc)) => {
            if live.puuid == saved_acc.puuid {
                let riot_id = live.riot_id();
                ActiveAccountState::VerifiedLcu {
                    puuid: live.puuid,
                    riot_id,
                    profile_icon_id: live.profile_icon_id,
                    summoner_level: live.summoner_level,
                }
            } else {
                ActiveAccountState::Mismatch {
                    lcu: live,
                    saved: saved_acc,
                }
            }
        }
        (Some(live), None) => ActiveAccountState::VerifiedLcu {
            puuid: live.puuid.clone(),
            riot_id: live.riot_id(),
            profile_icon_id: live.profile_icon_id,
            summoner_level: live.summoner_level,
        },
        (None, Some(saved_acc)) => ActiveAccountState::LinkedRiotId {
            puuid: saved_acc.puuid,
            riot_id: saved_acc.riot_id,
            region: saved_acc.region,
        },
        (None, None) => ActiveAccountState::Unlinked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_lcu(puuid: &str, name: &str) -> LcuSummoner {
        LcuSummoner {
            puuid: puuid.into(),
            game_name: name.into(),
            tag_line: "LAN".into(),
            profile_icon_id: 29,
            summoner_level: 145,
        }
    }

    fn sample_saved(puuid: &str, riot_id: &str) -> SavedAccountRef {
        SavedAccountRef {
            puuid: puuid.into(),
            riot_id: riot_id.into(),
            region: "LA1".into(),
        }
    }

    #[test]
    fn resolves_all_four_combined_link_states() {
        assert_eq!(resolve_active_account(None, None), ActiveAccountState::Unlinked);

        assert!(matches!(
            resolve_active_account(Some(sample_lcu("p1", "Main")), None),
            ActiveAccountState::VerifiedLcu { puuid, .. } if puuid == "p1"
        ));

        assert!(matches!(
            resolve_active_account(Some(sample_lcu("p1", "Main")), Some(sample_saved("p1", "Main#LAN"))),
            ActiveAccountState::VerifiedLcu { puuid, .. } if puuid == "p1"
        ));

        assert!(matches!(
            resolve_active_account(None, Some(sample_saved("p1", "Main#LAN"))),
            ActiveAccountState::LinkedRiotId { puuid, .. } if puuid == "p1"
        ));

        match resolve_active_account(
            Some(sample_lcu("p2", "Smurf")),
            Some(sample_saved("p1", "Main#LAN")),
        ) {
            ActiveAccountState::Mismatch { lcu, saved } => {
                assert_eq!(lcu.puuid, "p2");
                assert_eq!(saved.puuid, "p1");
            }
            other => panic!("expected mismatch, got {other:?}"),
        }
    }
}
