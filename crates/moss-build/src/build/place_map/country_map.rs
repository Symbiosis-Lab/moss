//! Country maps: a page whose markdown table is drawn as a world map with each
//! country coloured by one column, plus a legend, an as-of stamp and the rows
//! as text.
//!
//! The page's `country_map:` frontmatter names the column, its ordered
//! levels and the site's `shapes:` files ([`spec`]); the table is read from
//! the page body; and [`resolve`] joins each row to a feature of those files
//! (`place_map::shapes`), giving a [`resolve::Model`] plus the build problems
//! an author must see; moss draws no border of its own. [`render`] draws the
//! model in Equal Earth ([`projection`]), which keeps areas true so a colour
//! never claims more of the page than the country holds.

pub(crate) mod projection;
pub(crate) mod render;
pub(crate) mod resolve;
pub(crate) mod search;
pub(crate) mod spec;
