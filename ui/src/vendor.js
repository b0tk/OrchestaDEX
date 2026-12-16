import { basicSetup } from "codemirror";
import { EditorState, Compartment } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";
import { indentWithTab } from "@codemirror/commands";
import { HighlightStyle, StreamLanguage, syntaxHighlighting } from "@codemirror/language";
import { tags } from "@lezer/highlight";
import { rust } from "@codemirror/lang-rust";
import { javascript } from "@codemirror/lang-javascript";
import { python } from "@codemirror/lang-python";
import { html } from "@codemirror/lang-html";
import { css } from "@codemirror/lang-css";
import { json } from "@codemirror/lang-json";
import { sql } from "@codemirror/lang-sql";
import { markdown } from "@codemirror/lang-markdown";
import { lua } from "@codemirror/legacy-modes/mode/lua";
import { shell } from "@codemirror/legacy-modes/mode/shell";
import { toml } from "@codemirror/legacy-modes/mode/toml";
import { yaml } from "@codemirror/legacy-modes/mode/yaml";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import * as OrchestaCore from "./orchestrator-core.js";

window.OrchestaCore = OrchestaCore;

const nvHighlight = HighlightStyle.define([
  { tag: tags.keyword, color: "#00ffbb", fontWeight: "600" },
  { tag: [tags.name, tags.deleted, tags.character, tags.macroName], color: "#e2e8f0" },
  { tag: [tags.function(tags.variableName), tags.labelName], color: "#7dd3fc" },
  { tag: [tags.color, tags.constant(tags.name), tags.standard(tags.name)], color: "#f5b84a" },
  { tag: [tags.definition(tags.name), tags.separator], color: "#e2e8f0" },
  { tag: [tags.typeName, tags.className, tags.number, tags.changed, tags.annotation, tags.modifier, tags.self, tags.namespace], color: "#67e8f9" },
  { tag: [tags.operator, tags.operatorKeyword, tags.url, tags.escape, tags.regexp, tags.link], color: "#94a3b8" },
  { tag: [tags.meta, tags.comment], color: "#64748b", fontStyle: "italic" },
  { tag: tags.strong, fontWeight: "bold" },
  { tag: tags.emphasis, fontStyle: "italic" },
  { tag: tags.strikethrough, textDecoration: "line-through" },
  { tag: [tags.atom, tags.bool, tags.special(tags.variableName)], color: "#f5b84a" },
  { tag: [tags.processingInstruction, tags.string, tags.inserted], color: "#a7f3d0" },
  { tag: tags.invalid, color: "#ff5d6c" },
]);

const nvTheme = EditorView.theme(
  {
    "&": {
      color: "#e2e8f0",
      backgroundColor: "#0f1115",
      height: "100%",
      fontSize: "13px",
      fontFamily: '"SF Mono", "JetBrains Mono", ui-monospace, Menlo, monospace',
    },
    ".cm-content": {
      caretColor: "#00ffbb",
      padding: "12px 0",
    },
    ".cm-cursor, .cm-dropCursor": {
      borderLeftColor: "#00ffbb",
    },
    "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection": {
      backgroundColor: "rgba(0, 255, 187, 0.16)",
    },
    ".cm-panels": {
      backgroundColor: "#08090a",
      color: "#e2e8f0",
      borderBottom: "1px solid #1f2937",
    },
    ".cm-searchMatch": {
      backgroundColor: "rgba(30, 95, 116, 0.45)",
      outline: "1px solid #1e5f74",
    },
    ".cm-searchMatch.cm-searchMatch-selected": {
      backgroundColor: "rgba(0, 255, 187, 0.25)",
    },
    ".cm-activeLine": {
      backgroundColor: "rgba(255, 255, 255, 0.025)",
    },
    ".cm-gutters": {
      backgroundColor: "#0f1115",
      color: "#475569",
      borderRight: "1px solid #1f2937",
    },
    ".cm-activeLineGutter": {
      backgroundColor: "rgba(0, 255, 187, 0.06)",
      color: "#00ffbb",
    },
  },
  { dark: true }
);

function langForFilename(filename = "") {
  const lower = filename.toLowerCase();
  const ext = lower.includes(".") ? lower.split(".").pop() : lower;
  switch (ext) {
    case "rs":
      return { name: "Rust", ext: rust() };
    case "lua":
      return { name: "Lua", ext: StreamLanguage.define(lua) };
    case "js":
    case "mjs":
    case "cjs":
      return { name: "JavaScript", ext: javascript() };
    case "ts":
      return { name: "TypeScript", ext: javascript({ typescript: true }) };
    case "jsx":
      return { name: "JSX", ext: javascript({ jsx: true }) };
    case "tsx":
      return { name: "TSX", ext: javascript({ jsx: true, typescript: true }) };
    case "py":
      return { name: "Python", ext: python() };
    case "html":
    case "htm":
    case "svg":
      return { name: "HTML", ext: html() };
    case "css":
    case "scss":
      return { name: "CSS", ext: css() };
    case "json":
    case "jsonc":
      return { name: "JSON", ext: json() };
    case "sql":
      return { name: "SQL", ext: sql() };
    case "md":
    case "mdx":
      return { name: "Markdown", ext: markdown() };
    case "sh":
    case "zsh":
    case "bash":
      return { name: "Shell", ext: StreamLanguage.define(shell) };
    case "toml":
      return { name: "TOML", ext: StreamLanguage.define(toml) };
    case "yml":
    case "yaml":
      return { name: "YAML", ext: StreamLanguage.define(yaml) };
    default:
      return { name: "Texto", ext: [] };
  }
}

window.NVEditor = {
  create(container, { content = "", filename = "", onChange, onSave, onCursor } = {}) {
    const langComp = new Compartment();
    const langInfo = langForFilename(filename);

    const state = EditorState.create({
      doc: content,
      extensions: [
        basicSetup,
        nvTheme,
        syntaxHighlighting(nvHighlight),
        langComp.of(langInfo.ext),
        keymap.of([
          indentWithTab,
          {
            key: "Mod-s",
            run: () => {
              onSave?.();
              return true;
            },
          },
        ]),
        EditorView.updateListener.of((update) => {
          if (update.docChanged) {
            onChange?.(update.state.doc.toString());
          }
          if (update.selectionSet || update.docChanged) {
            const head = update.state.selection.main.head;
            const line = update.state.doc.lineAt(head);
            onCursor?.({ line: line.number, col: head - line.from + 1 });
          }
        }),
      ],
    });

    const view = new EditorView({ state, parent: container });
    return {
      langName: langInfo.name,
      getValue: () => view.state.doc.toString(),
      setDoc(newContent, newFilename) {
        const info = langForFilename(newFilename);
        view.dispatch({
          changes: { from: 0, to: view.state.doc.length, insert: newContent },
          effects: langComp.reconfigure(info.ext),
        });
        return info.name;
      },
      focus: () => view.focus(),
      destroy: () => view.destroy(),
    };
  },
  detectLanguage: (filename) => langForFilename(filename).name,
};

window.NVTerm = {
  create(container) {
    const term = new Terminal({
      cursorBlink: true,
      fontSize: 12,
      lineHeight: 1.35,
      fontFamily: '"SF Mono", "JetBrains Mono", ui-monospace, Menlo, monospace',
      theme: {
        background: "#08090a",
        foreground: "#e2e8f0",
        cursor: "#00ffbb",
        cursorAccent: "#08090a",
        selectionBackground: "rgba(0, 255, 187, 0.2)",
        black: "#0f1115",
        red: "#ff5d6c",
        green: "#00ffbb",
        yellow: "#f5b84a",
        blue: "#38bdf8",
        magenta: "#c084fc",
        cyan: "#22d3ee",
        white: "#e2e8f0",
      },
    });
    const fitAddon = new FitAddon();
    term.loadAddon(fitAddon);
    term.open(container);
    fitAddon.fit();
    return { term, fitAddon };
  },
};
