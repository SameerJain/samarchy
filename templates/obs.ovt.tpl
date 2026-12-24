/* created by Samarchy for Windows */
@OBSThemeMeta {
    name: 'Samarchy';
    id: 'com.samarchy.Theme';
    extends: 'PARENT';
    author: 'Samarchy';
    dark: 'IS_DARK';
}

@OBSThemeVars {
    --grey1: {{ mix background foreground 34% }};
    --grey2: {{ mix background foreground 28% }};
    --grey3: {{ mix background foreground 22% }};
    --grey4: {{ mix background foreground 17% }};
    --grey5: {{ mix background foreground 11% }};
    --grey6: {{ mix background foreground 5% }};
    --grey7: {{ background }};
    --grey8: {{ backgroundDark }};

    --bg_window: var(--grey7);
    --bg_base: var(--grey6);
    --bg_preview: var(--grey8);

    --primary: {{ mix background accent 35% }};
    --primary_light: {{ mix background accent 45% }};
    --primary_lighter: {{ accent }};
    --primary_dark: {{ mix background accent 28% }};
    --primary_darker: {{ mix background accent 20% }};

    --text: {{ foreground }};
    --text_light: {{ foreground }};
    --text_muted: {{ muted }};
    --text_disabled: {{ muted }};
    --text_inactive: {{ foreground }};
}
