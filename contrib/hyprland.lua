-- Floats the Passkey QR window from the moment it opens (Hyprland, Lua config).
--
-- Browser windows get their real title only after they have opened, which is too late
-- for window rules. So the helper writes the time to a file just before the window
-- opens, and this switches the rule on for the next browser window only.
do
    local browser = "^(zen.*|.*firefox.*)$"
    local rule = hl.window_rule({
        name    = "passkey-qr",
        match   = { class = browser },
        float   = true,
        center  = true,
        size    = { 400, "min(680, monitor_h - 80)" },
        enabled = false,
    })
    local handled -- time of the last announcement whose window has opened

    local function announced()
        local file = io.open((os.getenv("XDG_RUNTIME_DIR") or "") .. "/passkey-qr-window")
        if not file then return nil end
        local time = file:read("n")
        file:close()
        return time and time ~= handled and os.time() - time / 1000 < 5 and time or nil
    end

    -- New windows get their first title before they have a class and before rules apply.
    hl.on("window.title", function(w)
        if w and w.class == "" then rule:set_enabled(announced() ~= nil) end
    end)
    hl.on("window.open", function(w)
        if w and (w.class:find("^zen") or w.class:find("firefox")) then
            handled = announced() or handled
            rule:set_enabled(false)
        end
    end)
end
