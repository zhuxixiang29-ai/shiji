//! frontmatter 有序解析器 —— 全应用唯一一份（导入器与 Obsidian 同步共用）。
//! 设计原则：未知字段逐行原样保留；只更新 pg 命名空间的键值；
//! 字段顺序、注释、复杂 YAML 块一律不动。

#[derive(Debug, Clone)]
pub struct FrontmatterDoc {
    /// frontmatter 区原始行（不含 `---` 分隔线）；无 frontmatter 时为空
    pub lines: Vec<String>,
    /// 正文（frontmatter 之后的全部内容，原样保留）
    pub body: String,
    /// 原始文件是否有 frontmatter
    pub has_frontmatter: bool,
}

impl FrontmatterDoc {
    pub fn parse(text: &str) -> Self {
        let mut lines_iter = text.lines();
        if lines_iter.next().map(|l| l.trim()) != Some("---") {
            return FrontmatterDoc {
                lines: vec![],
                body: text.to_string(),
                has_frontmatter: false,
            };
        }
        let mut fm_lines: Vec<String> = Vec::new();
        let mut closed = false;
        let mut body_start = 1usize; // 已消费行数（含首行 ---）
        for line in lines_iter {
            body_start += 1;
            if line.trim() == "---" {
                closed = true;
                break;
            }
            fm_lines.push(line.to_string());
        }
        if !closed {
            // 没有闭合的 --- 视为无 frontmatter，全文当正文
            return FrontmatterDoc {
                lines: vec![],
                body: text.to_string(),
                has_frontmatter: false,
            };
        }
        let body = text.lines().skip(body_start).collect::<Vec<_>>().join("\n");
        // 保留原文末尾换行习惯
        let body = if text.ends_with('\n') && !body.is_empty() {
            format!("{body}\n")
        } else {
            body
        };
        FrontmatterDoc {
            lines: fm_lines,
            body,
            has_frontmatter: true,
        }
    }

    /// 读取简单 `key: value` 字段的值（忽略嵌套/列表行）。
    pub fn get(&self, key: &str) -> Option<String> {
        for line in &self.lines {
            if let Some((k, v)) = split_kv(line) {
                if k == key {
                    return Some(v.to_string());
                }
            }
        }
        None
    }

    /// 更新或追加字段；未知行原样保留。value 传 None 表示删除该字段。
    pub fn set(&mut self, key: &str, value: Option<&str>) {
        let mut found = false;
        let mut out: Vec<String> = Vec::with_capacity(self.lines.len() + 1);
        for line in &self.lines {
            match split_kv(line) {
                Some((k, _)) if k == key => {
                    found = true;
                    if let Some(v) = value {
                        out.push(format!("{key}: {v}"));
                    } // None → 丢弃该行
                }
                _ => out.push(line.clone()),
            }
        }
        if !found {
            if let Some(v) = value {
                out.push(format!("{key}: {v}"));
            }
        }
        self.lines = out;
    }

    /// 序列化回完整 Markdown 文本。
    pub fn serialize(&self) -> String {
        if !self.has_frontmatter && self.lines.is_empty() {
            return self.body.clone();
        }
        let mut s = String::from("---\n");
        for line in &self.lines {
            s.push_str(line);
            s.push('\n');
        }
        s.push_str("---\n");
        s.push_str(&self.body);
        s
    }
}

fn split_kv(line: &str) -> Option<(&str, &str)> {
    // 跳过缩进行（嵌套 YAML）、列表行、注释、空行
    if line.starts_with(char::is_whitespace)
        || line.starts_with('-')
        || line.starts_with('#')
        || line.trim().is_empty()
    {
        return None;
    }
    let (k, v) = line.split_once(':')?;
    let k = k.trim();
    if k.is_empty() || k.contains(char::is_whitespace) {
        return None;
    }
    Some((k, v.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_preserves_unknown_fields() {
        let src = "---\ntitle: 笔记\ncustom_field: 保留我\npg_id: 7\n---\n正文内容\n";
        let mut doc = FrontmatterDoc::parse(src);
        assert_eq!(doc.get("title").as_deref(), Some("笔记"));
        assert_eq!(doc.get("custom_field").as_deref(), Some("保留我"));
        assert_eq!(doc.get("pg_id").as_deref(), Some("7"));
        doc.set("pg_id", Some("8"));
        let out = doc.serialize();
        assert!(out.contains("pg_id: 8"));
        assert!(out.contains("custom_field: 保留我"));
        assert!(out.contains("正文内容"));
    }

    #[test]
    fn appends_new_field_and_keeps_body() {
        let src = "只有正文，没有头。\n";
        let mut doc = FrontmatterDoc::parse(src);
        assert!(!doc.has_frontmatter);
        doc.set("pg_id", Some("1"));
        let out = doc.serialize();
        assert!(out.starts_with("---\npg_id: 1\n---\n"));
        assert!(out.contains("只有正文，没有头。"));
    }

    #[test]
    fn removes_field() {
        let src = "---\na: 1\nb: 2\n---\nbody";
        let mut doc = FrontmatterDoc::parse(src);
        doc.set("a", None);
        let out = doc.serialize();
        assert!(!out.contains("a: 1"));
        assert!(out.contains("b: 2"));
    }

    #[test]
    fn unclosed_frontmatter_treated_as_body() {
        let src = "---\n没有闭合\n正文";
        let doc = FrontmatterDoc::parse(src);
        assert!(!doc.has_frontmatter);
        assert_eq!(doc.body, src);
    }
}
