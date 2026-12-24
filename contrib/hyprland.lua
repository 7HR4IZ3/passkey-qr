-- Floats the Passkey QR window in the middle of the screen (Hyprland, Lua config).
-- A window rule cannot do this: it is applied when the window opens, but Zen and
-- Firefox only set the window's title a moment later.
hl.on("window.title", function(w)
    if w and not w.floating and w.title:find("^Extension: %(Passkey QR%)") then
        local height = w.monitor and w.monitor.height / w.monitor.scale - 80 or 680
        hl.dispatch(hl.dsp.window.float({ action = "set", window = w }))
        hl.dispatch(hl.dsp.window.resize({ x = 400, y = math.floor(math.min(680, height)), window = w }))
        hl.dispatch(hl.dsp.window.center({ window = w }))
    end
end)
