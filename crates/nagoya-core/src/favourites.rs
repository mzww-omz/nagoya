//! Beatmapset favourites (v0.5.0).
//!
//! Per-user marks on beatmapset IDs, honored by the lazer gateway
//! (`POST /api/v2/beatmapsets/{id}/favourites`,
//! `GET /api/v2/me/beatmapset-favourites`, the `s=favourites` search
//! filter and `has_favourited`/`favourite_count` in set JSON).
//! Contracts evidenced against ppy/osu @ `88a1332`
//! (`PostBeatmapFavouriteRequest`, `GetMyFavouriteBeatmapSetsRequest`)
//! and ppy/osu-web @ `110e9d0`
//! (`Beatmapsets\FavouritesController@store`,
//! `Account\BeatmapsetFavouritesController@index`).
//!
//! The service verifies the acting user exists and is not restricted
//! (restricted accounts are treated as nonexistent) and — when
//! favouriting — that the beatmapset exists per the configured set
//! provider (osu-web `Beatmapset::findOrFail`). The beatmap content
//! itself never touches this service; only the (user, set) relationship
//! is persisted.

use std::sync::Arc;

use nagoya_beatmaps::{BeatmapLookupError, BeatmapSetProvider};
use nagoya_domain::{BeatmapsetId, UserId};
use nagoya_ranking::{Page, PageRequest};
use thiserror::Error;

use crate::ports::{FavouriteRepository, StorageError, UserRepository};

/// Favourite operation failures.
#[derive(Debug, Error)]
pub enum FavouriteError {
    #[error("storage failure: {0}")]
    Storage(#[from] StorageError),
    /// The acting user does not exist or is restricted (treated as
    /// nonexistent — the gateway answers 404, never 403, to avoid
    /// account enumeration).
    #[error("user is unknown")]
    UnknownUser,
    /// The beatmapset does not exist per the configured provider.
    #[error("beatmapset is unknown")]
    UnknownBeatmapset,
    /// The beatmapset provider could not answer.
    #[error("beatmapset provider unavailable: {0}")]
    ProviderUnavailable(String),
}

/// The favourites application service.
pub struct FavouriteService {
    favourites: Arc<dyn FavouriteRepository>,
    users: Arc<dyn UserRepository>,
    sets: Arc<dyn BeatmapSetProvider>,
}

impl FavouriteService {
    /// Create the service over the favourite repository, the user
    /// repository (existence/restricted checks) and the beatmapset
    /// provider (set existence checks).
    pub fn new(
        favourites: Arc<dyn FavouriteRepository>,
        users: Arc<dyn UserRepository>,
        sets: Arc<dyn BeatmapSetProvider>,
    ) -> Self {
        Self {
            favourites,
            users,
            sets,
        }
    }

    /// Resolve the acting user, enforcing the restricted policy.
    async fn acting_user(&self, user_id: UserId) -> Result<(), FavouriteError> {
        match self.users.find_user_by_id(user_id).await? {
            Some(stored) if !stored.user.restricted => Ok(()),
            _ => Err(FavouriteError::UnknownUser),
        }
    }

    /// Mark or unmark a beatmapset as favoured by the user
    /// (idempotent). Returns the set's favourite count after the
    /// operation (the osu-web `store` response carries
    /// `favourite_count`).
    pub async fn set_favourite(
        &self,
        user_id: UserId,
        set_id: BeatmapsetId,
        favourite: bool,
    ) -> Result<u64, FavouriteError> {
        self.acting_user(user_id).await?;
        if favourite {
            // osu-web `Beatmapset::findOrFail`: favouriting an unknown
            // set is a 404, never a silently stored mark.
            match self.sets.set_by_id(set_id).await {
                Ok(_) => {}
                Err(BeatmapLookupError::Unknown) => {
                    return Err(FavouriteError::UnknownBeatmapset)
                }
                Err(BeatmapLookupError::Unavailable(message)) => {
                    return Err(FavouriteError::ProviderUnavailable(message))
                }
            }
        }
        self.favourites
            .set_favourite(user_id, set_id, favourite)
            .await?;
        Ok(self.favourites.favourite_count(set_id).await?)
    }

    /// Whether the user has favoured the beatmapset.
    pub async fn is_favourite(
        &self,
        user_id: UserId,
        set_id: BeatmapsetId,
    ) -> Result<bool, FavouriteError> {
        Ok(self.favourites.is_favourite(user_id, set_id).await?)
    }

    /// All beatmapset IDs the user has favoured (input to the
    /// `s=favourites` search filter).
    pub async fn favourite_set_ids(
        &self,
        user_id: UserId,
    ) -> Result<Vec<BeatmapsetId>, FavouriteError> {
        Ok(self.favourites.favourite_set_ids(user_id).await?)
    }

    /// The user's favoured beatmapset IDs, paginated.
    pub async fn favourites_page(
        &self,
        user_id: UserId,
        page: PageRequest,
    ) -> Result<Page<BeatmapsetId>, FavouriteError> {
        Ok(self.favourites.favourites_page(user_id, page).await?)
    }

    /// The number of users that favoured a beatmapset.
    pub async fn favourite_count(&self, set_id: BeatmapsetId) -> Result<u64, FavouriteError> {
        Ok(self.favourites.favourite_count(set_id).await?)
    }
}
