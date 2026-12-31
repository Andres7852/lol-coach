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

/// Returns true for unencrypted LCU-local UUIDs (e.g. `d6b46adc-6c3a-597b-ab1a-225a60e7c071`).
/// Riot Developer API endpoints require key-encrypted PUUIDs (~78 chars base64url) from `account-v1`.
pub fn is_raw_lcu_uuid(puuid: &str) -> bool {
    let p = puuid.trim();
    if p.len() != 36 {
        return false;
    }
    let bytes = p.as_bytes();
    matches!((bytes[8], bytes[13], bytes[18], bytes[23]), (b'-', b'-', b'-', b'-'))
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| matches!(i, 8 | 13 | 18 | 23) || b.is_ascii_hexdigit())
}

fn normalized_riot_id(riot_id: &str) -> String {
    riot_id.trim().to_ascii_lowercase()
}

/// Resolves the active account using LCU (live logged-in client) as primary source
/// and saved Riot ID (`account-v1`) as fallback when the client is closed.
///
/// Compares accounts by normalized Riot ID (`gameName#tagLine`) because the LCU exposes
/// an unencrypted UUID while the Riot Web API returns a key-encrypted PUUID. When they
/// match, preserves `saved_acc.puuid` (the API-encrypted PUUID) so Web API calls succeed.
pub fn resolve_active_account(
    lcu: Option<LcuSummoner>,
    saved: Option<SavedAccountRef>,
) -> ActiveAccountState {
    match (lcu, saved) {
        (Some(live), Some(saved_acc)) => {
            let live_rid = live.riot_id();
            let same_riot_id = !live_rid.is_empty()
                && !saved_acc.riot_id.is_empty()
                && normalized_riot_id(&live_rid) == normalized_riot_id(&saved_acc.riot_id);
            let same_puuid = !live.puuid.is_empty() && live.puuid == saved_acc.puuid;
            if same_riot_id || same_puuid {
                let effective_puuid = if !saved_acc.puuid.is_empty() && !is_raw_lcu_uuid(&saved_acc.puuid) {
                    saved_acc.puuid
                } else {
                    live.puuid
                };
                ActiveAccountState::VerifiedLcu {
                    puuid: effective_puuid,
                    riot_id: live_rid,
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
            summoner_id: 123,
            account_id: 456,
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
    fn detects_raw_lcu_uuid_vs_encrypted_api_puuid() {
        assert!(is_raw_lcu_uuid("d6b46adc-6c3a-597b-ab1a-225a60e7c071"));
        assert!(!is_raw_lcu_uuid(
            "xK9mN2pQ8rT5vW1zA4bC7dE0fG3hI6jK9lM2nO5pQ8rS1tU4vW7xY0zA3bC6dE9fG2hI5jK8lM"
        ));
        assert!(!is_raw_lcu_uuid(""));
    }

    #[test]
    fn matches_same_riot_id_across_lcu_uuid_and_api_encrypted_puuid() {
        let encrypted = "xK9mN2pQ8rT5vW1zA4bC7dE0fG3hI6jK9lM2nO5pQ8rS1tU4vW7xY0zA3bC6dE9fG2hI5jK8lM";
        let state = resolve_active_account(
            Some(sample_lcu("d6b46adc-6c3a-597b-ab1a-225a60e7c071", "Main")),
            Some(sample_saved(encrypted, "main#lan")),
        );
        match state {
            ActiveAccountState::VerifiedLcu { puuid, riot_id, .. } => {
                assert_eq!(puuid, encrypted);
                assert_eq!(riot_id, "Main#LAN");
            }
            other => panic!("expected VerifiedLcu with encrypted puuid, got {other:?}"),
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
            Some(sample_lcu("d6b46adc-6c3a-597b-ab1a-225a60e7c071", "Smurf")),
            Some(sample_saved("encrypted-main-puuid", "Main#LAN")),
        ) {
            ActiveAccountState::Mismatch { lcu, saved } => {
                assert_eq!(lcu.game_name, "Smurf");
                assert_eq!(saved.riot_id, "Main#LAN");
            }
            other => panic!("expected mismatch, got {other:?}"),
        }
    }
}
