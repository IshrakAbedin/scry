//! Page selection: `--pages 1-3,7,10-` (1-based, inclusive, open-ended ranges allowed).

use std::fmt;
use std::str::FromStr;

/// Errors in a page selection.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PageRangeError {
    #[error("page selection is empty")]
    Empty,
    #[error("empty item in page selection `{0}`")]
    EmptyItem(String),
    #[error("`{0}`: pages start at 1")]
    Zero(String),
    #[error("`{0}`: range is reversed")]
    Reversed(String),
    #[error("`{0}`: a range needs a start page, e.g. `1-3`")]
    MissingStart(String),
    #[error("`{0}`: not a page number")]
    NotANumber(String),
    #[error("--pages {ranges} selects no pages of a {page_count}-page document")]
    NoPagesSelected { ranges: String, page_count: u32 },
}

/// One item: `a` (end = Some(a)), `a-b`, or `a-` (end = None).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PageRange {
    start: u32,
    end: Option<u32>,
}

impl PageRange {
    fn contains(self, page: u32) -> bool {
        page >= self.start && self.end.is_none_or(|end| page <= end)
    }
}

/// A parsed page selection, in the order the user wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageRanges(Vec<PageRange>);

impl PageRanges {
    /// Whether the 1-based `page` is selected (ignoring the document's length).
    pub fn contains(&self, page: u32) -> bool {
        self.0.iter().any(|r| r.contains(page))
    }

    /// The selected pages of a `page_count`-page document: sorted, unique, 1-based.
    /// Pages past the end are ignored; selecting none at all is an error.
    pub fn resolve(&self, page_count: u32) -> Result<Vec<u32>, PageRangeError> {
        let pages: Vec<u32> = (1..=page_count).filter(|&p| self.contains(p)).collect();
        if pages.is_empty() {
            return Err(PageRangeError::NoPagesSelected {
                ranges: self.to_string(),
                page_count,
            });
        }
        Ok(pages)
    }
}

impl FromStr for PageRanges {
    type Err = PageRangeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.trim().is_empty() {
            return Err(PageRangeError::Empty);
        }
        s.split(',')
            .map(|item| parse_item(item, s))
            .collect::<Result<Vec<_>, _>>()
            .map(PageRanges)
    }
}

fn parse_item(raw: &str, whole: &str) -> Result<PageRange, PageRangeError> {
    let item = raw.trim();
    if item.is_empty() {
        return Err(PageRangeError::EmptyItem(whole.to_owned()));
    }
    let number = |text: &str| -> Result<u32, PageRangeError> {
        let n: u32 = text
            .trim()
            .parse()
            .map_err(|_| PageRangeError::NotANumber(item.to_owned()))?;
        if n == 0 {
            return Err(PageRangeError::Zero(item.to_owned()));
        }
        Ok(n)
    };
    match item.split_once('-') {
        None => {
            let page = number(item)?;
            Ok(PageRange {
                start: page,
                end: Some(page),
            })
        }
        Some((start, end)) => {
            if start.trim().is_empty() {
                return Err(PageRangeError::MissingStart(item.to_owned()));
            }
            let start = number(start)?;
            if end.trim().is_empty() {
                return Ok(PageRange { start, end: None });
            }
            let end = number(end)?;
            if end < start {
                return Err(PageRangeError::Reversed(item.to_owned()));
            }
            Ok(PageRange {
                start,
                end: Some(end),
            })
        }
    }
}

impl fmt::Display for PageRanges {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, r) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str(",")?;
            }
            match r.end {
                Some(end) if end == r.start => write!(f, "{}", r.start)?,
                Some(end) => write!(f, "{}-{end}", r.start)?,
                None => write!(f, "{}-", r.start)?,
            }
        }
        Ok(())
    }
}
