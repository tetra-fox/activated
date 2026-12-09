# Strings

Watermark text in every language Microsoft wrote one for. Pulled from `explorer.exe` of Windows 11 24H2, build 26100.10068.

```sh
activated --title "Windows aktivieren" --body "Wechseln Sie zu den Einstellungen, um Windows zu aktivieren."
```

| Language                 | Tag          | `--title`                    | `--body`                                                       | Font                  |
| ------------------------ | ------------ | ---------------------------- | -------------------------------------------------------------- | --------------------- |
| Arabic                   | `ar-SA`      | `تنشيط Windows`              | `انتقل إلى الإعدادت لتنشيط Windows.`                           | Segoe UI              |
| Bulgarian                | `bg-BG`      | `Активирайте Windows`        | `Отворете настройките, за да активирате Windows.`              | Segoe UI              |
| Chinese (Simplified)     | `zh-CN`      | `激活 Windows`               | `转到“设置”以激活 Windows。`                                   | Microsoft YaHei UI    |
| Chinese (Traditional)    | `zh-TW`      | `啟用 Windows`               | `移至 [設定] 以啟用 Windows。`                                 | Microsoft JhengHei UI |
| Croatian                 | `hr-HR`      | `Aktivirajte sustav Windows` | `Idite u postavke da biste aktivirali Windows.`                | Segoe UI              |
| Czech                    | `cs-CZ`      | `Aktivujte Windows`          | `Přejděte do Nastavení a aktivujte systém Windows.`            | Segoe UI              |
| Danish                   | `da-DK`      | `Aktivér Windows`            | `Gå til Indstillinger for at aktivere Windows.`                | Segoe UI              |
| Dutch                    | `nl-NL`      | `Activeer Windows`           | `Ga naar Instellingen om Windows te activeren.`                | Segoe UI              |
| English (United Kingdom) | `en-GB`      | `Activate Windows`           | `Go to Settings to activate Windows.`                          | Segoe UI              |
| English (United States)  | `en-US`      | `Activate Windows`           | `Go to Settings to activate Windows.`                          | Segoe UI              |
| Estonian                 | `et-EE`      | `Windowsi aktiveerimine`     | `Windowsi aktiveerimiseks avage sätted.`                       | Segoe UI              |
| Finnish                  | `fi-FI`      | `Aktivoi Windows`            | `Siirry asetuksiin ja aktivoi Windows.`                        | Segoe UI              |
| French                   | `fr-FR`      | `Activer Windows`            | `Accédez aux paramètres pour activer Windows.`                 | Segoe UI              |
| German                   | `de-DE`      | `Windows aktivieren`         | `Wechseln Sie zu den Einstellungen, um Windows zu aktivieren.` | Segoe UI              |
| Greek                    | `el-GR`      | `Ενεργοποιήστε τα Windows`   | `Μετάβαση στις ρυθμίσεις για ενεργοποίηση των Windows.`        | Segoe UI              |
| Hebrew                   | `he-IL`      | `הפעל את Windows`            | `עבור אל 'הגדרות' כדי להפעיל את Windows.`                      | Segoe UI              |
| Hungarian                | `hu-HU`      | `Aktiválja a Windowst`       | `Aktiválja a Windows rendszert a Gépházban.`                   | Segoe UI              |
| Italian                  | `it-IT`      | `Attiva Windows`             | `Passa a Impostazioni per attivare Windows.`                   | Segoe UI              |
| Japanese                 | `ja-JP`      | `Windows のライセンス認証`   | `設定を開き、Windows のライセンス認証を行ってください。`       | Yu Gothic UI          |
| Korean                   | `ko-KR`      | `Windows 정품 인증`          | `[설정]으로 이동하여 Windows를 정품 인증합니다.`               | Malgun Gothic         |
| Latvian                  | `lv-LV`      | `Aktivizēt Windows`          | `Lai aktivizētu Windows, atveriet iestatījumus.`               | Segoe UI              |
| Lithuanian               | `lt-LT`      | `Aktyvinti „Windows“`        | `Norėdami suaktyvinti „Windows“, eikite į parametrus.`         | Segoe UI              |
| Norwegian Bokmal         | `nb-NO`      | `Aktiver Windows`            | `Gå til Innstillinger for å aktivere Windows.`                 | Segoe UI              |
| Polish                   | `pl-PL`      | `Aktywuj system Windows`     | `Przejdź do ustawień, aby aktywować system Windows.`           | Segoe UI              |
| Portuguese (Brazil)      | `pt-BR`      | `Ativar o Windows`           | `Acesse Configurações para ativar o Windows.`                  | Segoe UI              |
| Portuguese (Portugal)    | `pt-PT`      | `Ativar o Windows`           | `Aceda a Definições para ativar o Windows.`                    | Segoe UI              |
| Romanian                 | `ro-RO`      | `Activați Windows`           | `Accesați Setări pentru a activa Windows.`                     | Segoe UI              |
| Russian                  | `ru-RU`      | `Активация Windows`          | `Чтобы активировать Windows, перейдите в раздел "Параметры".`  | Segoe UI              |
| Serbian (Latin)          | `sr-Latn-RS` | `Aktivirajte Windows`        | `Idite u dijalog „Postavke“ da biste aktivirali Windows.`      | Segoe UI              |
| Slovak                   | `sk-SK`      | `Aktivujte systém Windows`   | `Ak chcete aktivovať Windows, prejdite na nastavenia.`         | Segoe UI              |
| Slovenian                | `sl-SI`      | `Aktivirajte sistem Windows` | `Če želite aktivirati sistem Windows, odprite nastavitve.`     | Segoe UI              |
| Spanish                  | `es-ES`      | `Activar Windows`            | `Ve a Configuración para activar Windows.`                     | Segoe UI              |
| Swedish                  | `sv-SE`      | `Aktivera Windows`           | `Gå till Inställningar om du vill aktivera Windows.`           | Segoe UI              |
| Thai                     | `th-TH`      | `เปิดใช้งาน Windows`         | `ไปที่ การตั้งค่า เพื่อเปิดใช้งาน Windows`                     | Leelawadee UI         |
| Turkish                  | `tr-TR`      | `Windows'u Etkinleştir`      | `Windows'u etkinleştirmek için Ayarlar'a gidin.`               | Segoe UI              |
| Ukrainian                | `uk-UA`      | `Активація Windows`          | `Перейдіть до розділу "Настройки", щоб активувати Windows.`    | Segoe UI              |

- Chinese, Japanese, Korean and Thai are drawn in their own fonts on Windows. `--font` takes the
  matching font file, since Segoe UI has no glyphs for them. The "UI" fonts are the second font
  in their `.ttc` files, which `--font-index 1` selects
- Arabic and Hebrew run right to left, so the watermark moves to the bottom left corner with
  its lines right-aligned, as on Windows
