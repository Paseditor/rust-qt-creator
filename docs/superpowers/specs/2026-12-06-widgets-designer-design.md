# Frame — этап 3: визуальный конструктор Widgets

## Зачем

Widgets-режим должен редактировать `.ui` визуально: форма, палитра,
дерево объектов, свойства, добавление и удаление виджетов, сохранение.

## Цели

- Открыть `.ui`, разобрать Qt Designer XML и показать форму на холсте.
- Дерево объектов с выбором; инспектор свойств выбранного виджета.
- Палитра: QLabel, QPushButton, QLineEdit, QComboBox, QCheckBox,
  QRadioButton, QSpinBox, QTextEdit, QGroupBox, QFrame.
- Добавление кликом и drag-and-drop в выбранный контейнер/лейаут.
- Редактирование `objectName`, `text`, `windowTitle`, `placeholderText`,
  `enabled`, `checked`, `geometry`, `toolTip` и других скалярных свойств.
- Удаление виджета.
- Переключение «Конструктор ↔ XML»; `Ctrl+S` сохраняет через
  существующий механизм документов.
- Сохранение неизвестных элементов/свойств/стилей: DOM правится
  точечно, а не пересобирается с нуля.

## Не цели

- Пиксельное совпадение с Qt Widgets: Qt-стили (`styleSheet`, шрифты,
  картинки) не исполняются, рисуется нейтральный предпросмотр.
- Полный движок лейаутов Qt; поддержаны VBox/HBox/Grid/Form и
  абсолютная геометрия в разумном приближении.
- Undo/redo, z-order, resize-хэндлы, выравнивание, resource-браузер.
- Qt Designer плагины и кастомные виджеты (рисуются заглушкой класса).

## Подходы

1. **DOM `xmltree` + egui-рендер (выбран).** Разбор в дерево, точечные
   правки XML, сериализация; предпросмотр на egui. Сохраняет чужие
   элементы и стили.
2. Регенерация `.ui` из собственной модели — проще, но теряет
   stylesheet/attribute/неизвестные узлы.
3. Встроить настоящий Qt Designer — невозможно без Qt-рантайма и
   отдельного C++/QML-проекта.

## Архитектура

```
src/designer.rs  UiDesigner, UiNode, parse/serialize, set_property,
                 rename/delete/add_widget, render(), widget_paths()
src/workspace.rs widgets_body, widgets_designer_view, widgets_xml_view,
                 draw_inspector
src/ui.rs        палитра в сайдбаре, drag-and-drop
src/app.rs       designer: Option<UiDesigner>, designer_view,
                 designer_set_property/rename/delete/add,
                 refresh_designer (сериализация + reparse + dirty)
```

## Поведение

- `UiDesigner::parse` читает `<ui><widget>` и раскладывает виджеты,
  лейауты, `grid_pos` и свойства.
- `render` рисует светлую форму в тёмном холсте, масштабируя её под
  панель; каждый виджет даёт `Hit` для выбора.
- Клик по холсту/дереву выбирает виджет; инспектор показывает
  `objectName` и скалярные свойства. Правки применяются по
  `lost_focus`/Enter и обновляют XML + `doc.text` + dirty.
- Палитра: клик добавляет в выбранный лейаут/контейнер; drag-and-drop
  выбирает виджет под курсором и добавляет туда.
- «XML» показывает исходник; «Конструктор» заново разбирает его.
- Ошибка разбора оставляет XML-режим и показывает сообщение.
- `Ctrl+S` пишет `doc.text` на диск.

## Проверка

- `colorpickerdialog.ui` (197×260, вложенные Grid/VBox, stylesheet)
  открывается, рисуется с цветами/рамками, выбирается `pushButton_tan`,
  свойства видны, форму можно растянуть ручками.
- `widgethdtform.ui` (847×457, QTabWidget, вложенные лейауты) разбирается
  без паники; показывается текущая вкладка (`currentIndex`).
- Добавление `QLineEdit` в корневой Grid создаёт `lineEdit1`, ставит
  dirty, XML-режим показывает изменённый документ.
- Undo/redo, дублирование, смена/разрыв лейаута, спейсеры, вкладки
  QTabWidget и сохранение покрыты тестами.
- `cargo test` (26 тестов) и `cargo build` без предупреждений.

## Что ещё можно добавить

- Signals/slots, resource/buddy/action редакторы.
- Z-order и перетаскивание между лейаутами.
- Точный рендер Qt-стилей и изображений из qrc.
- Undo для правок в XML-редакторе (сейчас там undo самого TextEdit).

