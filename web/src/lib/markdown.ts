/**
 * Small, dependency-free Markdown subset renderer for operator-published
 * news posts.
 *
 * It produces an AST that `Markdown.svelte` renders with ordinary
 * Svelte text nodes — raw HTML in posts is never interpreted. Supported:
 * headings, paragraphs, ordered/unordered lists, blockquotes, fenced
 * code, horizontal rules and inline strong/emphasis/code/links.
 */

export type InlineNode =
  | { type: 'text'; text: string }
  | { type: 'strong'; children: InlineNode[] }
  | { type: 'em'; children: InlineNode[] }
  | { type: 'code'; text: string }
  | { type: 'link'; href: string; children: InlineNode[] };

export type BlockNode =
  | { type: 'heading'; level: number; children: InlineNode[] }
  | { type: 'paragraph'; children: InlineNode[] }
  | { type: 'list'; ordered: boolean; items: InlineNode[][] }
  | { type: 'blockquote'; lines: string[] }
  | { type: 'code'; text: string }
  | { type: 'hr' };

function safeHref(raw: string): string | null {
  const href = raw.trim();
  if (!href) return null;
  if (href.startsWith('/') || href.startsWith('#')) return href;
  if (/^https?:\/\//i.test(href) || /^mailto:/i.test(href)) return href;
  return null;
}

export function parseInline(input: string): InlineNode[] {
  const nodes: InlineNode[] = [];
  let buffer = '';
  const flush = () => {
    if (buffer) {
      nodes.push({ type: 'text', text: buffer });
      buffer = '';
    }
  };
  let i = 0;
  while (i < input.length) {
    // Inline code.
    if (input[i] === '`') {
      const end = input.indexOf('`', i + 1);
      if (end !== -1) {
        flush();
        nodes.push({ type: 'code', text: input.slice(i + 1, end) });
        i = end + 1;
        continue;
      }
    }
    // Strong emphasis.
    if ((input[i] === '*' && input[i + 1] === '*') || (input[i] === '_' && input[i + 1] === '_')) {
      const marker = input.slice(i, i + 2);
      const end = input.indexOf(marker, i + 2);
      if (end !== -1 && end > i + 2) {
        flush();
        nodes.push({ type: 'strong', children: parseInline(input.slice(i + 2, end)) });
        i = end + 2;
        continue;
      }
    }
    // Emphasis.
    if (input[i] === '*' || input[i] === '_') {
      const marker = input[i];
      const end = input.indexOf(marker, i + 1);
      if (end !== -1 && end > i + 1 && !/\s/.test(input[i + 1])) {
        flush();
        nodes.push({ type: 'em', children: parseInline(input.slice(i + 1, end)) });
        i = end + 1;
        continue;
      }
    }
    // Link.
    if (input[i] === '[') {
      const labelEnd = input.indexOf(']', i + 1);
      if (labelEnd !== -1 && input[labelEnd + 1] === '(') {
        const hrefEnd = input.indexOf(')', labelEnd + 2);
        if (hrefEnd !== -1) {
          const href = safeHref(input.slice(labelEnd + 2, hrefEnd));
          if (href) {
            flush();
            nodes.push({
              type: 'link',
              href,
              children: parseInline(input.slice(i + 1, labelEnd))
            });
            i = hrefEnd + 1;
            continue;
          }
        }
      }
    }
    buffer += input[i];
    i += 1;
  }
  flush();
  return nodes;
}

function normalizeHeading(value: string): string {
  return value.replace(/[*_`#]/g, '').replace(/\s+/g, ' ').trim().toLowerCase();
}

/** Remove a leading heading that repeats the post title. */
export function stripTitleHeading(markdown: string, title: string): string {
  const normalized = markdown.replace(/\r\n?/g, '\n');
  const trimmed = normalized.trimStart();
  const match = /^(#{1,6})\s+(.+?)\s*$/m.exec(trimmed);
  if (match && trimmed.startsWith(match[0]) && normalizeHeading(match[2]) === normalizeHeading(title)) {
    return trimmed.slice(match[0].length).replace(/^\n+/, '');
  }
  return normalized;
}

/** Convert markdown to a single clean line for list previews. */
export function plainTextPreview(markdown: string, title?: string): string {
  const source = title ? stripTitleHeading(markdown, title) : markdown;
  let text = source
    .replace(/\r\n?/g, '\n')
    .replace(/```[\s\S]*?```/g, ' ')
    .replace(/`([^`]+)`/g, '$1')
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/^---+$/gm, ' ')
    .replace(/^#{1,6}\s+/gm, '')
    .replace(/^>\s?/gm, '')
    .replace(/^[-*+]\s+/gm, '')
    .replace(/^\d+\.\s+/gm, '')
    .replace(/[*_~#]/g, '')
    .replace(/\s+/g, ' ')
    .trim();
  if (text.length > 210) {
    const cut = text.slice(0, 210);
    const lastSpace = cut.lastIndexOf(' ');
    text = `${cut.slice(0, lastSpace > 150 ? lastSpace : 210).replace(/[\s·,;:-]+$/, '')}…`;
  }
  return text;
}

const BLOCK_START =
  /^(#{1,6}\s|>\s?|```|[-*+]\s+|\d+\.\s+|(?:---+|\*\*\*+|___+)\s*$)/;

export function parseMarkdown(markdown: string): BlockNode[] {
  const lines = markdown.replace(/\r\n?/g, '\n').split('\n');
  const blocks: BlockNode[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];

    if (!line.trim()) {
      i += 1;
      continue;
    }

    // Fenced code.
    if (line.trimStart().startsWith('```')) {
      const code: string[] = [];
      i += 1;
      while (i < lines.length && !lines[i].trimStart().startsWith('```')) {
        code.push(lines[i]);
        i += 1;
      }
      if (i < lines.length) i += 1;
      blocks.push({ type: 'code', text: code.join('\n') });
      continue;
    }

    // Horizontal rule.
    if (/^(?:---+|\*\*\*+|___+)\s*$/.test(line.trim())) {
      blocks.push({ type: 'hr' });
      i += 1;
      continue;
    }

    // Heading.
    const heading = /^(#{1,6})\s+(.*)$/.exec(line);
    if (heading) {
      blocks.push({
        type: 'heading',
        level: Math.min(4, heading[1].length),
        children: parseInline(heading[2].trim())
      });
      i += 1;
      continue;
    }

    // Blockquote (one or more consecutive '>' lines).
    if (/^>\s?/.test(line)) {
      const quoted: string[] = [];
      while (i < lines.length && /^>\s?/.test(lines[i])) {
        quoted.push(lines[i].replace(/^>\s?/, ''));
        i += 1;
      }
      blocks.push({ type: 'blockquote', lines: quoted });
      continue;
    }

    // Unordered list.
    if (/^[-*+]\s+/.test(line)) {
      const items: InlineNode[][] = [];
      while (i < lines.length && /^[-*+]\s+/.test(lines[i])) {
        items.push(parseInline(lines[i].replace(/^[-*+]\s+/, '').trim()));
        i += 1;
      }
      blocks.push({ type: 'list', ordered: false, items });
      continue;
    }

    // Ordered list.
    if (/^\d+\.\s+/.test(line)) {
      const items: InlineNode[][] = [];
      while (i < lines.length && /^\d+\.\s+/.test(lines[i])) {
        items.push(parseInline(lines[i].replace(/^\d+\.\s+/, '').trim()));
        i += 1;
      }
      blocks.push({ type: 'list', ordered: true, items });
      continue;
    }

    // Paragraph: collect until a blank line or a new block starts.
    const paragraph: string[] = [];
    while (i < lines.length && lines[i].trim() && !BLOCK_START.test(lines[i])) {
      paragraph.push(lines[i].trim());
      i += 1;
    }
    if (paragraph.length === 0) {
      // Defensive progress guard for malformed input.
      paragraph.push(lines[i].trim());
      i += 1;
    }
    blocks.push({ type: 'paragraph', children: parseInline(paragraph.join(' ')) });
  }

  return blocks;
}
