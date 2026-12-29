// Тексты лаунчера. {…} — подстановки. Ключи в обоих языках одни и те же (проверяет тест).
export const TEXT = {
  en: {
    news: 'dreamland News', links: 'Official links:', linkVersions: 'All versions on GitHub', linkIssues: 'Report a problem',
    yourSkin: 'Your skin:', changeSkin: 'Change skin', resetSkin: 'Use the default look', worldsFolder: 'Worlds folder',
    username: 'Username:', version: 'Version:', options: 'Options', keepOpen: 'Keep launcher open',
    latest: 'Latest ({v})', play: 'Play', download: 'Download', starting: 'Starting…', installed: 'Downloaded', size: '{mb} MB',
    loading: 'Loading the list of versions…', downloading: 'Downloading {v}: {done} of {mb} MB', cancel: 'Cancel', retry: 'Try again',
    startingLong: 'Starting {v}. The game unpacks first. The first start can take up to a minute.',
    ownWorlds: '{v} is an older version, so it keeps its own separate worlds.',
    noProfile: 'It asks for your name itself and does not show skins: those work from 1.14.0.',
    offline: 'No connection to GitHub. You can play the versions you have already downloaded.',
    offlineEmpty: 'Could not load the list of versions. Check your internet connection.',
    eNetwork: 'The download stopped. Check your internet connection and try again.', eChecksum: 'The file arrived damaged and was deleted. Try downloading it again.',
    eDisk: 'Could not write to the disk. Check that there is enough free space.', eStart: 'The game did not start. Your antivirus may have blocked it.',
    eMissing: 'This version is not downloaded yet.', eBusy: 'Wait for the current download to finish.', eInuse: 'Close the game first, then delete this version.',
    optionsTitle: 'Options', language: 'Language:', langAuto: 'Same as Windows ({name})', downloaded: 'Downloaded versions', none: 'Nothing downloaded yet.', remove: 'Delete',
    worldsStay: 'Deleting a version does not delete your worlds.', about: 'Launcher {v}', done: 'Done',
    skinTitle: 'Minecraft skin', skinHelp: 'Choose a skin file from Minecraft or drop it here. It must be a PNG, 64×64 or 64×32 pixels.', chooseFile: 'Choose file…',
    skinSaved: 'Skin saved. You will see it in the game from version 1.14.0.', skinCleared: 'The default look is back.',
    skinNotPng: 'This file is not a PNG picture.', skinSize: 'This picture is {w}×{h}. A skin must be 64×64 or 64×32 pixels.', skinBroken: 'This picture is damaged and cannot be opened.', skinEmpty: 'The face or the body on this picture is empty, so this is not a skin.',
  },
  ru: {
    news: 'Новости dreamland', links: 'Ссылки:', linkVersions: 'Все версии на GitHub', linkIssues: 'Сообщить о проблеме',
    yourSkin: 'Ваш скин:', changeSkin: 'Сменить скин', resetSkin: 'Вернуть обычный вид', worldsFolder: 'Папка с мирами',
    username: 'Имя игрока:', version: 'Версия:', options: 'Настройки', keepOpen: 'Не закрывать лаунчер',
    latest: 'Последняя ({v})', play: 'Играть', download: 'Скачать', starting: 'Запуск…', installed: 'Скачана', size: '{mb} МБ',
    loading: 'Загружаю список версий…', downloading: 'Скачиваю {v}: {done} из {mb} МБ', cancel: 'Отменить', retry: 'Повторить',
    startingLong: 'Запускаю {v}. Сначала игра распакуется. Первый запуск может занять до минуты.',
    ownWorlds: '{v} старее вашей игры, поэтому миры у неё свои, отдельные.',
    noProfile: 'Имя она спросит сама, а скины не показывает: они работают с 1.14.0.',
    offline: 'Нет связи с GitHub. Можно играть в уже скачанные версии.',
    offlineEmpty: 'Не удалось загрузить список версий. Проверьте интернет.',
    eNetwork: 'Загрузка прервалась. Проверьте интернет и попробуйте ещё раз.', eChecksum: 'Файл пришёл повреждённым и удалён. Скачайте его ещё раз.',
    eDisk: 'Не удалось записать на диск. Проверьте, хватает ли места.', eStart: 'Игра не запустилась. Возможно, её заблокировал антивирус.',
    eMissing: 'Эта версия ещё не скачана.', eBusy: 'Дождитесь конца текущей загрузки.', eInuse: 'Сначала закройте игру, потом удаляйте эту версию.',
    optionsTitle: 'Настройки', language: 'Язык:', langAuto: 'Как в Windows ({name})', downloaded: 'Скачанные версии', none: 'Пока ничего не скачано.', remove: 'Удалить',
    worldsStay: 'При удалении версии ваши миры остаются.', about: 'Лаунчер {v}', done: 'Готово',
    skinTitle: 'Скин из Minecraft', skinHelp: 'Выберите файл скина из Minecraft или перетащите его сюда. Нужен PNG размером 64×64 или 64×32 точки.', chooseFile: 'Выбрать файл…',
    skinSaved: 'Скин сохранён. В игре он виден с версии 1.14.0.', skinCleared: 'Обычный вид возвращён.',
    skinNotPng: 'Этот файл не картинка PNG.', skinSize: 'Размер картинки {w}×{h}. Скин должен быть 64×64 или 64×32 точки.', skinBroken: 'Картинка повреждена и не открывается.', skinEmpty: 'На картинке пустое лицо или тело, значит, это не скин.',
  },
};

export const LANG_NAMES = { en: 'English', ru: 'Русский' };
export const pickLanguage = (setting, system) => (TEXT[setting] ? setting : TEXT[system] ? system : 'en');
export const translate = (lang, key, vars = {}) => TEXT[lang][key].replace(/\{(\w+)\}/g, (_, k) => vars[k] ?? '');
