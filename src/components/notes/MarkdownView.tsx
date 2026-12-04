import { Fragment, ReactNode } from "react";

/**
 * 轻量 Markdown 渲染：只覆盖笔记里真正会出现的语法（标题、列表、引用、分割线、
 * 代码块、表格、加粗/斜体/行内代码/链接），不引第三方库。
 * 全部走 React 节点，不用 dangerouslySetInnerHTML，笔记里写了脚本也不会被执行。
 */

type Block =
  | { kind: "h"; level: number; text: string }
  | { kind: "p"; text: string }
  | { kind: "ul"; items: string[] }
  | { kind: "ol"; items: string[] }
  | { kind: "quote"; text: string }
  | { kind: "code"; lang: string; text: string }
  | { kind: "hr" }
  | { kind: "table"; head: string[]; rows: string[][] };

const INLINE = /(\*\*[^*\n]+\*\*|__[^_\n]+__|\*[^*\n]+\*|`[^`\n]+`|\[[^\]\n]+\]\([^)\n]+\))/g;

function inline(text: string, keyBase: string): ReactNode[] {
  const out: ReactNode[] = [];
  let last = 0;
  let i = 0;
  let m: RegExpExecArray | null;
  INLINE.lastIndex = 0;
  while ((m = INLINE.exec(text)) !== null) {
    if (m.index > last) out.push(text.slice(last, m.index));
    const tok = m[0];
    const key = `${keyBase}-${i++}`;
    if (tok.startsWith("**") || tok.startsWith("__")) {
      out.push(<strong key={key}>{tok.slice(2, -2)}</strong>);
    } else if (tok.startsWith("`")) {
      out.push(<code key={key}>{tok.slice(1, -1)}</code>);
    } else if (tok.startsWith("[")) {
      const link = /^\[([^\]]+)\]\(([^)]+)\)$/.exec(tok);
      if (link) {
        out.push(
          <a key={key} href={link[2]} title={link[2]} target="_blank" rel="noreferrer">
            {link[1]}
          </a>,
        );
      } else {
        out.push(tok);
      }
    } else {
      out.push(<em key={key}>{tok.slice(1, -1)}</em>);
    }
    last = m.index + tok.length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

function splitRow(line: string): string[] {
  return line
    .replace(/^\s*\|/, "")
    .replace(/\|\s*$/, "")
    .split("|")
    .map((c) => c.trim());
}

function isDivider(line: string): boolean {
  return /^\s*\|?[\s:|-]+\|[\s:|-]*$/.test(line) && line.includes("-");
}

/** 把正文切成块级结构；解析不了的按段落处理，宁可朴素也不要吞内容。 */
export function parseBlocks(src: string): Block[] {
  const lines = src.replace(/\r\n?/g, "\n").split("\n");
  const blocks: Block[] = [];
  let i = 0;

  while (i < lines.length) {
    const raw = lines[i];
    const line = raw.trimEnd();

    // 代码围栏
    const fence = /^\s*(```|~~~)\s*([\w+-]*)/.exec(line);
    if (fence) {
      const mark = fence[1];
      const lang = fence[2] ?? "";
      const buf: string[] = [];
      i++;
      while (i < lines.length && !lines[i].trimEnd().startsWith(mark)) {
        buf.push(lines[i]);
        i++;
      }
      i++; // 跳过收尾围栏
      blocks.push({ kind: "code", lang, text: buf.join("\n") });
      continue;
    }

    if (!line.trim()) {
      i++;
      continue;
    }

    // 分割线
    if (/^\s*([-*_])\s*(\1\s*){2,}$/.test(line)) {
      blocks.push({ kind: "hr" });
      i++;
      continue;
    }

    // 标题
    const h = /^\s{0,3}(#{1,6})\s+(.*)$/.exec(line);
    if (h) {
      blocks.push({ kind: "h", level: h[1].length, text: h[2].trim() });
      i++;
      continue;
    }

    // 引用：连续 > 行合并成一段
    if (/^\s*>/.test(line)) {
      const buf: string[] = [];
      while (i < lines.length && /^\s*>/.test(lines[i])) {
        buf.push(lines[i].replace(/^\s*>\s?/, ""));
        i++;
      }
      blocks.push({ kind: "quote", text: buf.join("\n").trim() });
      continue;
    }

    // 表格：表头 + 分隔行
    if (line.includes("|") && i + 1 < lines.length && isDivider(lines[i + 1])) {
      const head = splitRow(line);
      const rows: string[][] = [];
      i += 2;
      while (i < lines.length && lines[i].includes("|") && lines[i].trim()) {
        rows.push(splitRow(lines[i]));
        i++;
      }
      blocks.push({ kind: "table", head, rows });
      continue;
    }

    // 无序列表
    if (/^\s*[-*+]\s+/.test(line)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*[-*+]\s+/.test(lines[i])) {
        items.push(lines[i].replace(/^\s*[-*+]\s+/, ""));
        i++;
      }
      blocks.push({ kind: "ul", items });
      continue;
    }

    // 有序列表
    if (/^\s*\d+[.)]\s+/.test(line)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*\d+[.)]\s+/.test(lines[i])) {
        items.push(lines[i].replace(/^\s*\d+[.)]\s+/, ""));
        i++;
      }
      blocks.push({ kind: "ol", items });
      continue;
    }

    // 段落：吃到空行或下一个块级标记为止
    const buf: string[] = [];
    while (i < lines.length) {
      const cur = lines[i];
      if (
        !cur.trim() ||
        /^\s*(```|~~~)/.test(cur) ||
        /^\s{0,3}#{1,6}\s/.test(cur) ||
        /^\s*>/.test(cur) ||
        /^\s*[-*+]\s+/.test(cur) ||
        /^\s*\d+[.)]\s+/.test(cur)
      ) {
        break;
      }
      buf.push(cur.trim());
      i++;
    }
    if (buf.length) blocks.push({ kind: "p", text: buf.join("\n") });
    else i++; // 兜底，绝不死循环
  }
  return blocks;
}

export function MarkdownView({ text }: { text: string }) {
  const blocks = parseBlocks(text);
  return (
    <div className="md-body">
      {blocks.map((b, idx) => {
        const key = `b${idx}`;
        switch (b.kind) {
          case "h": {
            const Tag = (`h${Math.min(4, b.level)}`) as "h1";
            return <Tag key={key}>{inline(b.text, key)}</Tag>;
          }
          case "p":
            return (
              <p key={key}>
                {b.text.split("\n").map((line, k) => (
                  <Fragment key={`${key}-${k}`}>
                    {k > 0 && <br />}
                    {inline(line, `${key}-${k}`)}
                  </Fragment>
                ))}
              </p>
            );
          case "ul":
            return (
              <ul key={key}>
                {b.items.map((it, k) => (
                  <li key={`${key}-${k}`}>{inline(it, `${key}-${k}`)}</li>
                ))}
              </ul>
            );
          case "ol":
            return (
              <ol key={key}>
                {b.items.map((it, k) => (
                  <li key={`${key}-${k}`}>{inline(it, `${key}-${k}`)}</li>
                ))}
              </ol>
            );
          case "quote":
            return <blockquote key={key}>{inline(b.text, key)}</blockquote>;
          case "code":
            return (
              <pre key={key}>
                <code>{b.text}</code>
              </pre>
            );
          case "hr":
            return <hr key={key} />;
          case "table":
            return (
              <table key={key}>
                <thead>
                  <tr>
                    {b.head.map((c, k) => (
                      <th key={`${key}-h${k}`}>{inline(c, `${key}-h${k}`)}</th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {b.rows.map((r, ri) => (
                    <tr key={`${key}-r${ri}`}>
                      {r.map((c, ci) => (
                        <td key={`${key}-r${ri}-${ci}`}>{inline(c, `${key}-r${ri}-${ci}`)}</td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            );
          default:
            return null;
        }
      })}
    </div>
  );
}
