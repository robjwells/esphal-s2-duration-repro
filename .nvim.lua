vim.lsp.config("rust_analyzer", {
    settings = {
        ['rust-analyzer'] = {
            target = "xtensa-esp32s2-none-elf",
            check = {
                allTargets = false,
            }
        },
    },
})
