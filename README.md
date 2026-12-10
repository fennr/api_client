# API Client

Утилита для работы с API во внутреннем контуре с ограниченным доступом в интернет.

API подгружаются из `config.yaml`
```yaml
sources:
  - name: Credinform
    base_url: https://restapi.credinform.ru/api
    endpoints:
      - name: Balance Sheets
        url: /CompanyInformation/BalanceSheets
        headers: {}
        params:
          apiVersion: "1.9"
        body:
          isWithExtendedForms: false
          period:
            from: "2020-01-01T00:00:00"
            to: "2024-12-31T23:59:59"
```

Полный технический шаблон со всеми эндпоинтами — [`config.example.yaml`](config.example.yaml). Скопируйте его в `config.yaml`. Учётные данные Credinform можно вписать в YAML (`username`/`password`) или ввести в приложении: они сохранятся в системном хранилище (Keychain, Credential Manager или Secret Service), а если оно недоступно — только на текущую сессию. Описание API в формате TOML оставлено в [`config.example.toml`](config.example.toml).

## Интерфейс

- Source, API и Company ID собраны в верхней панели; последний выбор сохраняется между запусками.
- Блок `Request body` сворачивается, если у эндпоинта нет тела. Заголовок показывает, валиден ли JSON, а `Format` приводит его к двум пробелам.
- Высота панелей делится перетаскиванием серой полосы между ними; при фокусе на полосе работают стрелки вверх/вниз.
- `Response` занимает весь остаток высоты. `Expand` разворачивает ответ на весь экран, `Esc` возвращает прежний размер.
- `Cmd+Enter` (`Ctrl+Enter` в Windows/Linux) отправляет запрос.
- Чип `Credentials` у поля Source показывает, откуда взяты учётные данные, и открывает диалог ввода. Пароль хранится в системном keychain и не возвращается в интерфейс.

## Recommended IDE Setup

- [VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)
