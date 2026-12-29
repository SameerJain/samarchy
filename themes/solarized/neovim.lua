return {
	{
		"maxmx03/solarized.nvim",
		priority = 1000,
	},
	{
		"LazyVim/LazyVim",
		opts = {
			colorscheme = function()
				vim.o.background = "dark"
				vim.cmd.colorscheme("solarized")
			end,
		},
	},
}
