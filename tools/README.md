# RustyYTMusic — Visual UI Inspection Tool

Skript [inspect_ui.ps1](file:///e:/Programy/RustyYTMusic/tools/inspect_ui.ps1) slouží pro rychlé testování a vizuální kontrolu skutečného běžícího okna `rusty-ytmusic.exe` (najde hlavní Iced/wgpu okno přes `EnumWindows`, udělá PNG screenshot do `tools/screenshots/`, umí klikat/psát a vypíše živý stav HTTP bridge).

## Použití

```powershell
# Kompletní prohlídka všech hlavních obrazovek (Home, Explore, Library, Lyrics, Settings)
.\tools\inspect_ui.ps1 -Launch -KillExisting -Tour -WaitSeconds 5 -CloseAfter

# Jen stav běžící aplikace (RAM, aktuální skladba, shuffle, repeat, lyrics)
.\tools\inspect_ui.ps1 -Status

# Spustit aplikaci, kliknout na search bar, vyhledat skladbu a vyfotit výsledek
.\tools\inspect_ui.ps1 -Launch -OutName search -ClickRelX 580 -ClickRelY 26 -TypeText "Ed Sheeran" -PressEnter -WaitSeconds 4

# Vyfotit už běžící okno
.\tools\inspect_ui.ps1 -OutName current_view
```

Screenshoty se ukládají do `tools/screenshots/*.png` (můžu je přímo číst přes `read_file` a hned na nich ladit vzhled i rozložení).
