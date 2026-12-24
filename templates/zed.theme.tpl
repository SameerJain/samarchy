{
  "$schema": "https://zed.dev/schema/themes/v0.2.0.json",
  "name": "Samarchy",
  "author": "Samarchy",
  "themes": [
    {
      "name": "Samarchy",
      "appearance": "{{ theme_type }}",
      "style": {
        "border": "{{ mix background foreground 15% }}",
        "border.variant": "{{ mix background foreground 10% }}",
        "border.focused": "{{ accent }}",
        "border.selected": "{{ accent }}",
        "border.disabled": "{{ mix background foreground 10% }}",
        "elevated_surface.background": "{{ mix background foreground 5% }}",
        "surface.background": "{{ backgroundDark }}",
        "background": "{{ backgroundDark }}",
        "element.background": "{{ mix background foreground 8% }}",
        "element.hover": "{{ mix background foreground 12% }}",
        "element.active": "{{ mix background foreground 18% }}",
        "element.selected": "{{ mix background foreground 18% }}",
        "element.disabled": "{{ mix background foreground 5% }}",
        "ghost_element.hover": "{{ mix background foreground 12% }}",
        "ghost_element.active": "{{ mix background foreground 18% }}",
        "ghost_element.selected": "{{ mix background foreground 18% }}",
        "text": "{{ foreground }}",
        "text.muted": "{{ mix foreground background 20% }}",
        "text.placeholder": "{{ muted }}",
        "text.disabled": "{{ muted }}",
        "text.accent": "{{ accent }}",
        "icon": "{{ foreground }}",
        "icon.muted": "{{ mix foreground background 20% }}",
        "icon.disabled": "{{ muted }}",
        "icon.placeholder": "{{ muted }}",
        "icon.accent": "{{ accent }}",
        "status_bar.background": "{{ backgroundDark }}",
        "title_bar.background": "{{ backgroundDark }}",
        "title_bar.inactive_background": "{{ backgroundDark }}",
        "toolbar.background": "{{ background }}",
        "tab_bar.background": "{{ backgroundDark }}",
        "tab.inactive_background": "{{ backgroundDark }}",
        "tab.active_background": "{{ background }}",
        "panel.background": "{{ backgroundDark }}",
        "scrollbar.thumb.background": "{{ mix background foreground 22% }}",
        "scrollbar.thumb.hover_background": "{{ mix background foreground 32% }}",
        "scrollbar.track.background": "{{ background }}",
        "editor.background": "{{ background }}",
        "editor.foreground": "{{ foreground }}",
        "editor.gutter.background": "{{ background }}",
        "editor.subheader.background": "{{ mix background foreground 5% }}",
        "editor.active_line.background": "{{ mix background foreground 6% }}",
        "editor.highlighted_line.background": "{{ mix background foreground 10% }}",
        "editor.line_number": "{{ muted }}",
        "editor.active_line_number": "{{ foreground }}",
        "editor.invisible": "{{ muted }}",
        "link_text.hover": "{{ accent }}",
        "terminal.background": "{{ background }}",
        "terminal.foreground": "{{ foreground }}",
        "terminal.ansi.black": "{{ black }}",
        "terminal.ansi.bright_black": "{{ bright_black }}",
        "terminal.ansi.red": "{{ red }}",
        "terminal.ansi.bright_red": "{{ bright_red }}",
        "terminal.ansi.green": "{{ green }}",
        "terminal.ansi.bright_green": "{{ bright_green }}",
        "terminal.ansi.yellow": "{{ yellow }}",
        "terminal.ansi.bright_yellow": "{{ bright_yellow }}",
        "terminal.ansi.blue": "{{ blue }}",
        "terminal.ansi.bright_blue": "{{ bright_blue }}",
        "terminal.ansi.magenta": "{{ magenta }}",
        "terminal.ansi.bright_magenta": "{{ bright_magenta }}",
        "terminal.ansi.cyan": "{{ cyan }}",
        "terminal.ansi.bright_cyan": "{{ bright_cyan }}",
        "terminal.ansi.white": "{{ white }}",
        "terminal.ansi.bright_white": "{{ bright_white }}",
        "conflict": "{{ yellow }}",
        "conflict.background": "{{ mix background yellow 12% }}",
        "conflict.border": "{{ mix background yellow 35% }}",
        "created": "{{ green }}",
        "created.background": "{{ mix background green 12% }}",
        "created.border": "{{ mix background green 35% }}",
        "deleted": "{{ red }}",
        "deleted.background": "{{ mix background red 12% }}",
        "deleted.border": "{{ mix background red 35% }}",
        "error": "{{ red }}",
        "error.background": "{{ mix background red 12% }}",
        "error.border": "{{ mix background red 35% }}",
        "hint": "{{ muted }}",
        "hint.background": "{{ mix background muted 12% }}",
        "hint.border": "{{ mix background muted 35% }}",
        "hidden": "{{ muted }}",
        "hidden.background": "{{ mix background muted 12% }}",
        "hidden.border": "{{ mix background muted 35% }}",
        "ignored": "{{ muted }}",
        "ignored.background": "{{ mix background muted 12% }}",
        "ignored.border": "{{ mix background muted 35% }}",
        "info": "{{ blue }}",
        "info.background": "{{ mix background blue 12% }}",
        "info.border": "{{ mix background blue 35% }}",
        "modified": "{{ yellow }}",
        "modified.background": "{{ mix background yellow 12% }}",
        "modified.border": "{{ mix background yellow 35% }}",
        "predictive": "{{ muted }}",
        "predictive.background": "{{ mix background muted 12% }}",
        "predictive.border": "{{ mix background muted 35% }}",
        "renamed": "{{ blue }}",
        "renamed.background": "{{ mix background blue 12% }}",
        "renamed.border": "{{ mix background blue 35% }}",
        "success": "{{ green }}",
        "success.background": "{{ mix background green 12% }}",
        "success.border": "{{ mix background green 35% }}",
        "unreachable": "{{ muted }}",
        "unreachable.background": "{{ mix background muted 12% }}",
        "unreachable.border": "{{ mix background muted 35% }}",
        "warning": "{{ yellow }}",
        "warning.background": "{{ mix background yellow 12% }}",
        "warning.border": "{{ mix background yellow 35% }}",
        "version_control.added": "{{ green }}",
        "version_control.modified": "{{ yellow }}",
        "version_control.deleted": "{{ red }}",
        "search.match_background": "{{ accent }}40",
        "editor.document_highlight.read_background": "{{ accent }}40",
        "players": [
          {
            "cursor": "{{ cursor }}",
            "background": "{{ accent }}",
            "selection": "{{ selectionBackground }}"
          }
        ],
        "syntax": {
          "comment": {
            "color": "{{ muted }}"
          },
          "keyword": {
            "color": "{{ magenta }}"
          },
          "string": {
            "color": "{{ green }}"
          },
          "number": {
            "color": "{{ yellow }}"
          },
          "boolean": {
            "color": "{{ yellow }}"
          },
          "constant": {
            "color": "{{ yellow }}"
          },
          "function": {
            "color": "{{ blue }}"
          },
          "type": {
            "color": "{{ cyan }}"
          },
          "constructor": {
            "color": "{{ blue }}"
          },
          "attribute": {
            "color": "{{ yellow }}"
          },
          "tag": {
            "color": "{{ red }}"
          },
          "property": {
            "color": "{{ blue }}"
          },
          "operator": {
            "color": "{{ foreground }}"
          },
          "punctuation": {
            "color": "{{ foreground }}"
          },
          "variable": {
            "color": "{{ foreground }}"
          },
          "title": {
            "color": "{{ blue }}"
          },
          "preproc": {
            "color": "{{ magenta }}"
          },
          "link_uri": {
            "color": "{{ cyan }}"
          },
          "link_text": {
            "color": "{{ blue }}"
          },
          "label": {
            "color": "{{ accent }}"
          },
          "hint": {
            "color": "{{ muted }}"
          },
          "predictive": {
            "color": "{{ muted }}"
          },
          "comment.doc": {
            "color": "{{ muted }}"
          },
          "string.escape": {
            "color": "{{ cyan }}"
          },
          "string.regex": {
            "color": "{{ cyan }}"
          },
          "variable.special": {
            "color": "{{ red }}"
          },
          "text.literal": {
            "color": "{{ green }}"
          },
          "diff.plus": {
            "color": "{{ green }}"
          },
          "diff.minus": {
            "color": "{{ red }}"
          }
        }
      }
    }
  ]
}
