{
  "name": "Samarchy",
  "globals": {
    "background": "{{ background }}",
    "foreground": "{{ foreground }}",
    "caret": "{{ cursor }}",
    "accent": "{{ accent }}",
    "line_highlight": "{{ mix background foreground 8% }}",
    "selection": "{{ selectionBackground }}",
    "selection_foreground": "{{ selectionForeground }}",
    "gutter": "{{ background }}",
    "gutter_foreground": "{{ muted }}",
    "guide": "{{ mix background foreground 15% }}",
    "active_guide": "{{ accent }}",
    "find_highlight": "{{ yellow }}",
    "find_highlight_foreground": "{{ background }}",
    "misspelling": "{{ red }}"
  },
  "rules": [
    { "scope": "comment, punctuation.definition.comment", "foreground": "{{ muted }}" },
    { "scope": "string", "foreground": "{{ green }}" },
    { "scope": "constant", "foreground": "{{ yellow }}" },
    { "scope": "constant.character.escape, string.regexp", "foreground": "{{ cyan }}" },
    { "scope": "keyword, storage", "foreground": "{{ magenta }}" },
    { "scope": "keyword.operator, punctuation", "foreground": "{{ foreground }}" },
    { "scope": "entity.name.function, variable.function, support.function, markup.heading", "foreground": "{{ blue }}" },
    { "scope": "entity.name.type, entity.name.class, support.type, support.class, storage.type", "foreground": "{{ cyan }}" },
    { "scope": "entity.name.tag, invalid", "foreground": "{{ red }}" },
    { "scope": "entity.other.attribute-name", "foreground": "{{ yellow }}" },
    { "scope": "markup.inserted", "foreground": "{{ green }}" },
    { "scope": "markup.deleted", "foreground": "{{ red }}" }
  ]
}
