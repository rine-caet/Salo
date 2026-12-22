// Journal markdown to HTML. Raw HTML stays text (the parser never reads it), images show their
// alt text instead of loading, links get target/rel (JournalText sends taps to the browser),
// headings start at h3 (sheet titles are h2), checklists are display-only, tables are wrapped
// so a wide one scrolls in its own box. A single Enter is a line break.
import MarkdownIt from 'markdown-it';

type Md = InstanceType<typeof MarkdownIt>;
type Token = ReturnType<Md['parse']>[number];

const TASK = /^\[([ xX])\][ \t]/;

function build(links: boolean): Md {
  const md = new MarkdownIt({ html: false, breaks: true, linkify: true, typographer: false });
  // Only addresses with a scheme become links: "main.rs" or "notes.md" stay words.
  md.linkify.set({ fuzzyLink: false });

  md.core.ruler.push('salo_journal', (state) => {
    const tokens = state.tokens;
    tokens.forEach((t, i) => {
      if (t.type === 'heading_open' || t.type === 'heading_close') {
        t.tag = `h${Math.min(6, Number(t.tag.slice(1)) + 2)}`;
      }
      if (t.type !== 'inline' || tokens[i - 2]?.type !== 'list_item_open') return;
      const first = t.children?.[0];
      const m = first?.type === 'text' ? TASK.exec(first.content) : null;
      if (!first || !m || !t.children) return;
      first.content = first.content.slice(m[0].length);
      const box = new state.Token('html_inline', '', 0);
      box.content = `<input type="checkbox" disabled${m[1] === ' ' ? '' : ' checked'}> `;
      t.children.unshift(box);
    });
  });

  const r = md.renderer.rules;
  r.table_open = () => '<div class="md-table"><table>\n';
  r.table_close = () => '</table></div>\n';
  r.image = (tokens: Token[], idx, options, env, self) =>
    `<span class="md-alt">${md.utils.escapeHtml(self.renderInlineAsText(tokens[idx].children ?? [], options, env))}</span>`;
  if (links) {
    r.link_open = (tokens: Token[], idx, options, _env, self) => {
      tokens[idx].attrSet('target', '_blank');
      tokens[idx].attrSet('rel', 'noopener noreferrer');
      return self.renderToken(tokens, idx, options);
    };
  } else {
    r.link_open = () => '';
    r.link_close = () => '';
  }
  return md;
}

const withLinks = build(true);
const withoutLinks = build(false);

export function renderJournal(body: string, opts: { links?: boolean } = {}): string {
  return (opts.links === false ? withoutLinks : withLinks).render(body);
}
