{
  "name": "Samarchy",
  "type": "custom",
  "background": {
    "primary": "{{ background }}",
    "diff": {
      "added": "{{ mix background green 20% }}",
      "removed": "{{ mix background red 20% }}"
    }
  },
  "text": {
    "primary": "{{ foreground }}",
    "secondary": "{{ mix foreground background 25% }}",
    "link": "{{ blue }}",
    "accent": "{{ accent }}"
  },
  "border": { "default": "{{ mix background foreground 30% }}" },
  "status": {
    "success": "{{ green }}",
    "warning": "{{ yellow }}",
    "error": "{{ red }}"
  },
  "ui": {
    "comment": "{{ muted }}",
    "symbol": "{{ cyan }}",
    "active": "{{ accent }}",
    "focus": "{{ accent }}",
    "gradient": ["{{ accent }}", "{{ magenta }}", "{{ cyan }}"]
  }
}
