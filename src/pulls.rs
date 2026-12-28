//! Pull requests on GitHub that need the user. Only reads.

use std::{process::Command, time::Duration};

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::tuios;

const QUERY: &str = "query {
  viewer { login }
  mine: search(type: ISSUE, first: 50, query: \"is:pr is:open archived:false author:@me\") {
    nodes { ... on PullRequest {
      url
      comments(last: 1) { nodes { at: createdAt author { login } } }
      reviews(last: 1) { nodes { at: submittedAt author { login } } }
    } }
  }
  asked: search(type: ISSUE, first: 50, query: \"is:pr is:open archived:false user-review-requested:@me\") {
    nodes { ... on PullRequest { url author { login } } }
  }
}";

#[derive(Deserialize)]
struct Answer {
    data: Data,
}

#[derive(Deserialize)]
struct Data {
    viewer: Author,
    mine: Nodes<Mine>,
    asked: Nodes<Asked>,
}

#[derive(Deserialize)]
struct Nodes<T> {
    nodes: Vec<T>,
}

#[derive(Deserialize)]
struct Author {
    login: String,
}

#[derive(Deserialize)]
struct Mine {
    url: String,
    comments: Nodes<Remark>,
    reviews: Nodes<Remark>,
}

#[derive(Deserialize)]
struct Remark {
    at: Option<String>,
    author: Option<Author>,
}

#[derive(Deserialize)]
struct Asked {
    url: String,
    author: Option<Author>,
}

pub(crate) struct Pull {
    /// The link and the time of the last remark, so that a new remark is news again.
    pub(crate) key: (String, String),
    /// Leaves out the title and the remark: a stranger can write them, and an agent reads this.
    pub(crate) line: String,
}

pub(crate) fn waiting() -> Result<Vec<Pull>> {
    let mut command = Command::new("gh");
    command.args(["api", "graphql", "-f", &format!("query={QUERY}")]);
    let answer = tuios::output(command, Some(Duration::from_secs(30)))?;
    let Data { viewer, mine, asked } =
        serde_json::from_str::<Answer>(&answer).context("unexpected answer from gh")?.data;
    let mine = mine.nodes.into_iter().filter_map(|pull| {
        let remarks = pull.comments.nodes.into_iter().chain(pull.reviews.nodes);
        let last = remarks.max_by(|a, b| a.at.cmp(&b.at))?;
        let by = login(last.author);
        let line = format!("{} | New comment or review by {by}", pull.url);
        (by != viewer.login).then(|| Pull { key: (pull.url, last.at.unwrap_or_default()), line })
    });
    let asked = asked.nodes.into_iter().map(|pull| {
        let line = format!("{} | {} asks for your review", pull.url, login(pull.author));
        Pull { key: (pull.url, String::new()), line }
    });
    Ok(mine.chain(asked).collect())
}

/// GitHub has no author for a deleted account.
fn login(author: Option<Author>) -> String {
    author.map_or_else(|| "ghost".to_owned(), |author| author.login)
}
