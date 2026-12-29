return {
	{
		"lalitmee/cobalt2.nvim",
		dependencies = { "tjdevries/colorbuddy.nvim", tag = "v1.0.0" },
		priority = 1000,
	},
	{
		"LazyVim/LazyVim",
		opts = {
			colorscheme = function()
				require("colorbuddy").colorscheme("cobalt2")
			end,
		},
	},
}
