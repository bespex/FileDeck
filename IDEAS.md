# IDEAS

<!-- Entwürfe. Nicht ohne ausdrückliche Freigabe umsetzen. -->

## Weitere Cloud-Speicher über rclone
`rclone` ist installiert und hat schon ein Google-Drive-Remote eingerichtet. Ein generischer
rclone-Provider (am besten über `rclone rcd` mit JSON-API) würde mit einem Adapter Dutzende Speicher
anbinden; erkannte Remotes könnten von selbst im Quai erscheinen.

## Überschreiben in Proton als neue Version
Statt die alte Datei beim Überschreiben in den Papierkorb zu legen (`replace`), könnte QuaiDeck in Proton
Drive eine neue Version anlegen (`create-new-revision`): die Versionsgeschichte bleibt, der Papierkorb
füllt sich nicht.
