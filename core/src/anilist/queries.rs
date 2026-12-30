//! GraphQL documents. Fields match `parse.rs`.

/// What a poster card needs.
const LIGHT: &str = "id title { romaji english } coverImage { extraLarge large color } \
format episodes status averageScore season seasonYear";

/// Light fields plus what Home, Schedule and Details show: banner, synopsis and genres.
const RICH: &str = "id title { romaji english } coverImage { extraLarge large color } \
format episodes status averageScore season seasonYear bannerImage description(asHtml: false) genres";

pub fn search() -> String {
    format!(
        "query ($page: Int, $search: String, $season: MediaSeason, $year: Int, $genre: String, \
$tag: String, $status: MediaStatus, $format: MediaFormat, $sort: [MediaSort]) {{ \
Page(page: $page, perPage: 24) {{ \
media(type: ANIME, search: $search, season: $season, seasonYear: $year, genre: $genre, \
tag: $tag, status: $status, format: $format, sort: $sort, isAdult: false) {{ {LIGHT} }} }} }}"
    )
}

pub fn details() -> String {
    format!(
        "query ($id: Int) {{ Media(id: $id, type: ANIME) {{ {RICH} duration \
nextAiringEpisode {{ episode airingAt }} \
startDate {{ year month day }} \
trailer {{ id site }} idMal \
externalLinks {{ site url type }} \
streamingEpisodes {{ title thumbnail }} \
studios {{ edges {{ isMain node {{ name isAnimationStudio }} }} }} \
relations {{ edges {{ relationType node {{ {LIGHT} type }} }} }} \
recommendations(perPage: 12, sort: RATING_DESC) {{ nodes {{ mediaRecommendation {{ {LIGHT} }} }} }} }} }}"
    )
}

/// Titles a studio or producer worked on, most popular first.
pub fn studio() -> String {
    format!(
        "query ($search: String, $page: Int) {{ Studio(search: $search) {{ \
media(sort: POPULARITY_DESC, page: $page, perPage: 25) {{ pageInfo {{ hasNextPage }} \
nodes {{ {LIGHT} type isAdult }} }} }} }}"
    )
}

/// Episodes airing between `$from` and `$to`, soonest first.
pub fn airing() -> String {
    format!(
        "query ($page: Int, $from: Int, $to: Int) {{ \
Page(page: $page, perPage: 50) {{ \
airingSchedules(airingAt_greater: $from, airingAt_lesser: $to, sort: TIME) {{ \
episode airingAt media {{ {RICH} isAdult }} }} }} }}"
    )
}

/// Episodes that aired before `$now`, newest first.
pub fn latest() -> String {
    format!(
        "query ($page: Int, $now: Int) {{ \
Page(page: $page, perPage: 30) {{ \
airingSchedules(airingAt_lesser: $now, sort: TIME_DESC) {{ \
episode airingAt media {{ {LIGHT} bannerImage isAdult }} }} }} }}"
    )
}

/// All main lists on Home, in one request.
pub fn home() -> String {
    format!(
        "query ($now: Int, $season: MediaSeason, $year: Int) {{ \
spotlight: Page(perPage: 8) {{ media(type: ANIME, sort: TRENDING_DESC, status: RELEASING, isAdult: false) {{ {RICH} }} }} \
popular: Page(perPage: 20) {{ media(type: ANIME, sort: POPULARITY_DESC, isAdult: false) {{ {RICH} }} }} \
trending: Page(perPage: 20) {{ media(type: ANIME, sort: TRENDING_DESC, isAdult: false) {{ {LIGHT} }} }} \
top_rated: Page(perPage: 20) {{ media(type: ANIME, sort: SCORE_DESC, isAdult: false) {{ {LIGHT} }} }} \
movies: Page(perPage: 20) {{ media(type: ANIME, format: MOVIE, sort: POPULARITY_DESC, isAdult: false) {{ {LIGHT} }} }} \
upcoming: Page(perPage: 20) {{ media(type: ANIME, status: NOT_YET_RELEASED, sort: POPULARITY_DESC, isAdult: false) {{ {LIGHT} }} }} \
season: Page(perPage: 20) {{ media(type: ANIME, season: $season, seasonYear: $year, sort: POPULARITY_DESC, isAdult: false) {{ {LIGHT} }} }} \
updated: Page(perPage: 20) {{ media(type: ANIME, status: RELEASING, sort: UPDATED_AT_DESC, isAdult: false) {{ {LIGHT} }} }} \
latest: Page(perPage: 18) {{ airingSchedules(airingAt_lesser: $now, sort: TIME_DESC) {{ \
episode airingAt media {{ {LIGHT} bannerImage isAdult }} }} }} }}"
    )
}

/// Ten curated genre and tag shelves in one lightweight request.
pub fn categories() -> String {
    format!(
        "query {{ \
action: Page(perPage: 16) {{ media(type: ANIME, genre: \"Action\", sort: POPULARITY_DESC, isAdult: false) {{ {LIGHT} }} }} \
fantasy: Page(perPage: 16) {{ media(type: ANIME, genre: \"Fantasy\", sort: POPULARITY_DESC, isAdult: false) {{ {LIGHT} }} }} \
isekai: Page(perPage: 16) {{ media(type: ANIME, tag: \"Isekai\", sort: POPULARITY_DESC, isAdult: false) {{ {LIGHT} }} }} \
romance: Page(perPage: 16) {{ media(type: ANIME, genre: \"Romance\", sort: POPULARITY_DESC, isAdult: false) {{ {LIGHT} }} }} \
comedy: Page(perPage: 16) {{ media(type: ANIME, genre: \"Comedy\", sort: POPULARITY_DESC, isAdult: false) {{ {LIGHT} }} }} \
sci_fi: Page(perPage: 16) {{ media(type: ANIME, genre: \"Sci-Fi\", sort: POPULARITY_DESC, isAdult: false) {{ {LIGHT} }} }} \
adventure: Page(perPage: 16) {{ media(type: ANIME, genre: \"Adventure\", sort: POPULARITY_DESC, isAdult: false) {{ {LIGHT} }} }} \
thriller: Page(perPage: 16) {{ media(type: ANIME, genre: \"Thriller\", sort: POPULARITY_DESC, isAdult: false) {{ {LIGHT} }} }} \
slice_of_life: Page(perPage: 16) {{ media(type: ANIME, genre: \"Slice of Life\", sort: POPULARITY_DESC, isAdult: false) {{ {LIGHT} }} }} \
shounen: Page(perPage: 16) {{ media(type: ANIME, tag: \"Shounen\", sort: POPULARITY_DESC, isAdult: false) {{ {LIGHT} }} }} }}"
    )
}
