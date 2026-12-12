//! Read-only lists. Remote links are display data, never API routes.
use crate::{i18n::Language, model::string, provider::Provider};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feed {
    Inbox,
    Releases,
    Commits,
}

pub struct Entry<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    pub kind: &'a str,
    pub date: &'a str,
    pub body: &'a str,
}

fn field<'a>(row: &'a Value, paths: &[&str]) -> &'a str {
    paths
        .iter()
        .find_map(|p| row.pointer(p)?.as_str().filter(|s| !s.is_empty()))
        .unwrap_or("—")
}

impl Feed {
    pub fn title(self, lang: Language) -> &'static str {
        match self {
            Self::Inbox => lang.text("Inbox", "Входящие"),
            Self::Releases => lang.text("Releases", "Релизы"),
            Self::Commits => lang.text("Commits", "Коммиты"),
        }
    }

    pub fn entry(self, row: &Value, lang: Language) -> Entry<'_> {
        match self {
            Self::Inbox => Entry {
                title: field(row, &["/subject/title", "/target/title", "/body"]),
                subtitle: field(
                    row,
                    &[
                        "/repository/full_name",
                        "/project/path_with_namespace",
                        "/project/name",
                    ],
                ),
                kind: field(row, &["/reason", "/action_name"]),
                date: field(row, &["/updated_at", "/created_at"]),
                body: field(row, &["/body", "/subject/type", "/target_type"]),
            },
            Self::Commits => Entry {
                title: field(row, &["/title", "/commit/message"])
                    .lines()
                    .next()
                    .unwrap_or("—"),
                subtitle: field(row, &["/sha", "/id"]),
                kind: field(row, &["/commit/author/name", "/author_name"]),
                date: field(row, &["/commit/author/date", "/authored_date"]),
                body: field(row, &["/message", "/commit/message"]),
            },
            Self::Releases => Entry {
                title: field(row, &["/name", "/tag_name"]),
                subtitle: string(row, "tag_name"),
                kind: if row["draft"] == true {
                    lang.text("Draft", "Черновик")
                } else if row["prerelease"] == true {
                    lang.text("Prerelease", "Предрелиз")
                } else if row["upcoming_release"] == true {
                    lang.text("Upcoming", "Ожидается")
                } else {
                    lang.text("Release", "Релиз")
                },
                date: field(row, &["/published_at", "/released_at", "/created_at"]),
                body: field(row, &["/body", "/description"]),
            },
        }
    }

    pub fn describe(self, row: &Value, lang: Language) -> String {
        let item = self.entry(row, lang);
        let mut lines = vec![
            item.title.into(),
            item.subtitle.into(),
            format!("{}  ·  {}", item.kind, item.date),
            String::new(),
            item.body.into(),
        ];
        if self == Self::Releases {
            for path in ["/assets", "/assets/links", "/assets/sources"] {
                if let Some(assets) = row
                    .pointer(path)
                    .and_then(Value::as_array)
                    .filter(|a| !a.is_empty())
                {
                    lines.push(String::new());
                    lines.push(lang.text("Files", "Файлы").into());
                    for file in assets {
                        let size = file["size"]
                            .as_u64()
                            .map(|n| format!("  ·  {n} B"))
                            .unwrap_or_default();
                        lines.push(format!("  {}{size}", field(file, &["/name", "/format"])));
                    }
                }
            }
        }
        let url = field(
            row,
            &["/html_url", "/web_url", "/_links/self", "/target_url"],
        );
        if url != "—" && self != Self::Inbox {
            lines.push(String::new());
            lines.push(url.into());
        }
        lines.join("\n")
    }
}

pub(crate) fn demo(feed: Feed, provider: Provider, language: Language) -> Value {
    let title = language.text(
        "Refine upstream retries",
        "Уточнить повторы запросов к upstream",
    );
    let other = language.text(
        "Cover the empty workspace",
        "Проверить пустое рабочее пространство",
    );
    let date = "2026-10-28T02:30:00Z";
    let notes=language.text("Retry transient read failures with a small, bounded budget.\n\n## Migration\nNo changes required.","Ограничено число повторных попыток чтения при сбоях сети.\n\n## Обновление\nИзменять настройки не требуется.");
    let sha = "7f3a91cb812db72aaa45b65f4c213930b25ea321";
    match (feed, provider) {
        (Feed::Inbox, Provider::Github) => json!([
            {"id":"81","unread":true,"reason":"review_requested","repository":{"full_name":"demo/api-gateway","id":101},"subject":{"title":title,"type":"PullRequest","url":"https://api.github.com/repos/demo/api-gateway/pulls/42"},"updated_at":date},
            {"id":"82","unread":true,"reason":"mention","repository":{"full_name":"demo/web-console","id":102},"subject":{"title":other,"type":"Issue"},"updated_at":date}
        ]),
        (Feed::Inbox, Provider::Gitlab) => json!([
            {"id":25,"action_name":"review_requested","state":"pending","project":{"id":101,"path_with_namespace":"platform/core/api-gateway"},"target_type":"MergeRequest","target":{"title":title,"iid":42},"created_at":date},
            {"id":26,"action_name":"mentioned","state":"pending","project":{"id":102,"path_with_namespace":"products/console/web-console"},"target_type":"Issue","target":{"title":other},"created_at":date}
        ]),
        (Feed::Releases, Provider::Github) => json!([
            {"name":"Release candidate","tag_name":"v2.1.0-rc.1","prerelease":true,"body":notes,"published_at":date,"assets":[{"name":"linux-x64.tar.gz","size":587200}]},
            {"name":"Stable","tag_name":"v2.0.0","body":"First stable build","published_at":"2026-09-10"}
        ]),
        (Feed::Releases, Provider::Gitlab) => {
            json!([{"name":"Gateway","tag_name":"v2.1.0","description":notes,"released_at":date,"assets":{"sources":[{"format":"tar.gz"}]}}])
        }
        (Feed::Commits, Provider::Github) => {
            json!([{"sha":sha,"commit":{"message":title,"author":{"name":"Alex","date":date}}}])
        }
        (Feed::Commits, Provider::Gitlab) => {
            json!([{"id":sha,"title":title,"message":title,"author_name":"Alex","authored_date":date}])
        }
    }
}
