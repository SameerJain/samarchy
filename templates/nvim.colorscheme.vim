" created by Samarchy for Windows (vanilla Neovim colorscheme, set :colorscheme samarchy)
if exists('g:colors_name') | unlet g:colors_name | endif
set background={{ theme_type }}
set termguicolors

hi clear
if exists('syntax_on') | syntax reset | endif
let g:colors_name = 'samarchy'

hi Normal        guifg={{ foreground }} guibg={{ background }} ctermfg=15 ctermbg=0
hi NormalNC      guifg={{ foreground }} guibg={{ background }}
hi EndOfBuffer   guifg={{ color8 }} guibg={{ background }}
hi NonText       guifg={{ color8 }} guibg={{ background }}
hi Cursor        guifg={{ cursor }} guibg={{ cursor }} ctermfg=0 ctermbg=7
hi CursorLine    guibg={{ mix background color8 20% }}
hi CursorLineNr  guifg={{ accent }} guibg={{ background }} gui=bold
hi LineNr        guifg={{ color8 }} guibg={{ background }}
hi Visual        guifg={{ selection_foreground }} guibg={{ selection_background }} ctermfg=0 ctermbg=7
hi Search        guifg={{ selection_foreground }} guibg={{ selection_background }} ctermfg=0 ctermbg=7
hi IncSearch     guifg={{ selection_foreground }} guibg={{ accent }} ctermfg=0 ctermbg=6
hi StatusLine    guifg={{ foreground }} guibg={{ color8 }} gui=bold
hi StatusLineNC  guifg={{ foreground }} guibg={{ background }}
hi WildMenu      guifg={{ background }} guibg={{ accent }} ctermfg=0 ctermbg=6
hi Comment       guifg={{ muted }} guibg={{ background }} gui=italic ctermfg=8
hi Constant      guifg={{ color4 }} guibg={{ background }} ctermfg=12
hi String        guifg={{ color2 }} guibg={{ background }} ctermfg=10
hi Character     guifg={{ color2 }} guibg={{ background }} ctermfg=10
hi Number        guifg={{ color3 }} guibg={{ background }} ctermfg=11
hi Float         guifg={{ color3 }} guibg={{ background }} ctermfg=11
hi Boolean       guifg={{ color5 }} guibg={{ background }} ctermfg=13
hi Identifier    guifg={{ accent }} guibg={{ background }} ctermfg=14
hi Function      guifg={{ accent }} guibg={{ background }} gui=bold ctermfg=14
hi Statement     guifg={{ color5 }} guibg={{ background }} gui=bold ctermfg=13
hi Keyword       guifg={{ color5 }} guibg={{ background }} ctermfg=13
hi Operator      guifg={{ color5 }} guibg={{ background }} ctermfg=13
hi Type          guifg={{ color3 }} guibg={{ background }} ctermfg=11
hi StorageClass  guifg={{ color5 }} guibg={{ background }} ctermfg=13
hi Structure     guifg={{ color3 }} guibg={{ background }} ctermfg=11
hi PreProc       guifg={{ color1 }} guibg={{ background }} ctermfg=9
hi Include       guifg={{ color1 }} guibg={{ background }} ctermfg=9
hi Define        guifg={{ color1 }} guibg={{ background }} ctermfg=9
hi Macro         guifg={{ color1 }} guibg={{ background }} ctermfg=9
hi Special       guifg={{ color6 }} guibg={{ background }} ctermfg=14
hi SpecialChar   guifg={{ color6 }} guibg={{ background }} ctermfg=14
hi SpecialComment guifg={{ muted }} guibg={{ background }} gui=italic ctermfg=8
hi Delimiter     guifg={{ color8 }} guibg={{ background }} ctermfg=8
hi Error         guifg={{ color1 }} guibg={{ background }} gui=bold ctermfg=9
hi Todo          guifg={{ color0 }} guibg={{ color3 }} gui=bold ctermfg=0 ctermbg=11
hi TabLine       guifg={{ foreground }} guibg={{ color8 }} ctermfg=15 ctermbg=8
hi TabLineSel    guifg={{ accent }} guibg={{ background }} gui=bold ctermfg=14 ctermbg=0
hi TabLineFill   guifg={{ foreground }} guibg={{ background }} ctermfg=15 ctermbg=0
hi VertSplit     guifg={{ color8 }} guibg={{ background }} ctermfg=8
hi DiffAdd       guifg={{ color2 }} guibg={{ background }} ctermfg=10
hi DiffDelete    guifg={{ color1 }} guibg={{ background }} ctermfg=9
hi DiffChange    guifg={{ color3 }} guibg={{ background }} ctermfg=11
hi DiffText      guifg={{ background }} guibg={{ color3 }} ctermfg=0 ctermbg=11
hi Directory     guifg={{ color4 }} guibg={{ background }} ctermfg=12
hi ErrorMsg      guifg={{ background }} guibg={{ color1 }} gui=bold ctermfg=0 ctermbg=9
hi WarningMsg    guifg={{ color3 }} guibg={{ background }} gui=bold ctermfg=11
hi Question      guifg={{ accent }} guibg={{ background }} ctermfg=14
hi Title         guifg={{ accent }} guibg={{ background }} gui=bold ctermfg=14
hi SpellBad      guifg={{ color1 }} guibg={{ background }} gui=undercurl ctermfg=9
