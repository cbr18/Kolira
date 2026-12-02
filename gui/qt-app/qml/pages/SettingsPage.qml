import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import org.kde.kirigami 2.20 as Kirigami
import org.kde.kirigami.platform as Platform
import org.kde.kquickcontrols as KQuickControls
import Components 1.0

Kirigami.ScrollablePage {
    padding: Platform.Units.gridUnit
    id: page

    title: qsTr("Settings")

    readonly property bool glassMode: themeController.isGlass

    FolderDialog {
        id: wallpaperDirDialog
        title: qsTr("Choose wallpaper directory")
        currentFolder: settingsController.wallpaperDirectory !== ""
            ? Qt.url("file://" + settingsController.wallpaperDirectory)
            : ""
        onAccepted: settingsController.setWallpaperDirectoryUrl(selectedFolder)
    }

    background: Rectangle {
        color: page.glassMode ? ThemeColors.glassPanel() : ThemeColors.pageBg(page.glassMode)
    }

    // Single top-level layout: ScrollablePage only anchors its child
    // left/right, so everything must live inside a layout.
    ColumnLayout {
        spacing: Platform.Units.largeSpacing

        // ─── Profile Apply Mode ───
        Kirigami.Card {
            Layout.fillWidth: true

            background: Rectangle {
                radius: Platform.Units.smallSpacing
                border.width: 1
                color: ThemeColors.cardBg(page.glassMode)
                border.color: ThemeColors.cardBorder(page.glassMode)
            }

            contentItem: ColumnLayout {
                spacing: Platform.Units.mediumSpacing

                Kirigami.Heading {
                    level: 2
                    text: qsTr("Profile Apply Mode")
                    color: ThemeColors.fgColor(page.glassMode)
                }

                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    font.pointSize: TypeScale.caption
                    color: ThemeColors.dimColor(page.glassMode)
                    text: qsTr("Only for legacy snapshot profiles. Themes (theme packages) always apply exactly what they define; convert old profiles with \"kolira migrate --all\".")
                }

                Kirigami.FormLayout {
                    Layout.fillWidth: true

                    ColumnLayout {
                        Kirigami.FormData.label: qsTr("Mode")
                        spacing: Platform.Units.mediumSpacing

                        RadioButton {
                            id: modeAll
                            text: qsTr("Apply ALL components (default)")
                            autoExclusive: true
                            hoverEnabled: true
                            ToolTip.text: qsTr("Apply all tracked components when switching profiles")
                            ToolTip.visible: hovered
                            onClicked: if (checked) settingsController.defaultComponentsMode = "all"
                            Binding {
                                target: modeAll
                                property: "checked"
                                value: settingsController.defaultComponentsMode === "all"
                                restoreMode: Binding.RestoreBindingOrValue
                            }
                        }

                        RadioButton {
                            id: modeCustom
                            text: qsTr("Apply SELECTED components only")
                            autoExclusive: true
                            hoverEnabled: true
                            ToolTip.text: qsTr("Choose which components to apply per profile")
                            ToolTip.visible: hovered
                            onClicked: if (checked) settingsController.defaultComponentsMode = "custom"
                            Binding {
                                target: modeCustom
                                property: "checked"
                                value: settingsController.defaultComponentsMode === "custom"
                                restoreMode: Binding.RestoreBindingOrValue
                            }
                        }
                    }
                }

                // Custom components selection (visible when custom mode)
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: Platform.Units.mediumSpacing
                    visible: settingsController.defaultComponentsMode === "custom"

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 1
                        color: ThemeColors.subtleBorder(page.glassMode)
                    }

                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        text: qsTr("Select components to include when applying/saving profiles:")
                        font.pointSize: TypeScale.caption
                        color: ThemeColors.dimColor(page.glassMode)
                    }

                    // Component checkboxes grouped by category
                    Repeater {
                        model: trackedAppsController.categories
                        delegate: ComponentCategoryGroup {
                            category: modelData
                            selectedComponents: settingsController.customComponents
                            availableComponents: settingsController.availableComponents
                            glassMode: page.glassMode
                            onSelectionChanged: (components) => settingsController.customComponents = components
                        }
                    }
                }
            }
        }

        // ─── Wallpaper Settings ───
        Kirigami.Card {
            Layout.fillWidth: true

            background: Rectangle {
                radius: Platform.Units.smallSpacing
                border.width: 1
                color: ThemeColors.cardBg(page.glassMode)
                border.color: ThemeColors.cardBorder(page.glassMode)
            }

            contentItem: ColumnLayout {
                spacing: Platform.Units.mediumSpacing

                Kirigami.Heading {
                    level: 2
                    text: qsTr("Wallpaper")
                    color: ThemeColors.fgColor(page.glassMode)
                }

                Kirigami.FormLayout {
                    Layout.fillWidth: true

                    RowLayout {
                        Kirigami.FormData.label: qsTr("Wallpaper directory")

                        TextField {
                            Layout.fillWidth: true
                            text: settingsController.wallpaperDirectory
                            placeholderText: qsTr("Automatic: XDG Pictures/Wallpaper")
                            onEditingFinished: settingsController.wallpaperDirectory = text
                        }
                        AppButton {
                            icon.name: "folder-open"
                            flat: true
                            Accessible.name: qsTr("Choose wallpaper directory")
                            ToolTip.text: qsTr("Choose a directory…")
                            ToolTip.visible: hovered
                            onClicked: wallpaperDirDialog.open()
                        }
                    }
                }
            }
        }

        // ─── UI Settings ───
        Kirigami.Card {
            Layout.fillWidth: true

            background: Rectangle {
                radius: Platform.Units.smallSpacing
                border.width: 1
                color: ThemeColors.cardBg(page.glassMode)
                border.color: ThemeColors.cardBorder(page.glassMode)
            }

            contentItem: ColumnLayout {
                spacing: Platform.Units.mediumSpacing

                Kirigami.Heading {
                    level: 2
                    text: qsTr("Application")
                    color: ThemeColors.fgColor(page.glassMode)
                }

                Kirigami.FormLayout {
                    Layout.fillWidth: true

                    // Which core implementation to use. Applied on restart:
                    // controllers build their core once at startup.
                    ComboBox {
                        id: coreCombo
                        Layout.fillWidth: true
                        Kirigami.FormData.label: qsTr("Core")
                        model: [{value:"core",label:qsTr("Rust core")},{value:"auto",label:qsTr("Automatic")}]
                        textRole: "label"
                        valueRole: "value"
                        onActivated: settingsController.coreBackend = currentValue
                        Binding {
                            target: coreCombo
                            property: "currentIndex"
                            value: coreCombo.model.findIndex(function(item) { return item.value === settingsController.coreBackend })
                            restoreMode: Binding.RestoreBindingOrValue
                        }
                    }

                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        // Single core: both values name it; the choice is only
                        // recorded for the next start.
                        text: qsTr("Running: %1 — restart the app to apply.").arg(settingsController.activeCore)
                        color: ThemeColors.fgColor(page.glassMode)
                        opacity: 0.7
                        font.pointSize: TypeScale.caption
                    }
                }
            }
        }

        // ─── Automation (per user: what applying a theme may do by itself) ───
        Kirigami.Card {
            Layout.fillWidth: true

            background: Rectangle {
                radius: Platform.Units.smallSpacing
                border.width: 1
                color: ThemeColors.cardBg(page.glassMode)
                border.color: ThemeColors.cardBorder(page.glassMode)
            }

            contentItem: ColumnLayout {
                spacing: Platform.Units.mediumSpacing

                Kirigami.Heading {
                    level: 2
                    text: qsTr("Automation")
                    color: ThemeColors.fgColor(page.glassMode)
                }
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    color: ThemeColors.dimColor(page.glassMode)
                    text: qsTr("What applying a theme may do by itself. Ask — offer it each time; Always — just do it; Never — skip it.")
                }
                AutomationList {
                    Layout.fillWidth: true
                    glassMode: page.glassMode
                    items: settingsController.automationItems
                    onChosen: (key, policy) => settingsController.setAutomation(key, policy)
                }
            }
        }

        // ─── Behavior Settings ───
        Kirigami.Card {
            Layout.fillWidth: true

            background: Rectangle {
                radius: Platform.Units.smallSpacing
                border.width: 1
                color: ThemeColors.cardBg(page.glassMode)
                border.color: ThemeColors.cardBorder(page.glassMode)
            }

            contentItem: ColumnLayout {
                spacing: Platform.Units.mediumSpacing

                Kirigami.Heading {
                    level: 2
                    text: qsTr("Behavior")
                    color: ThemeColors.fgColor(page.glassMode)
                }

                Kirigami.FormLayout {
                    Layout.fillWidth: true

                    Switch {
                        id: autoApplySwitch
                        Kirigami.FormData.label: qsTr("Auto-apply last profile on startup")
                        onToggled: settingsController.autoApplyOnStartup = checked
                        Binding {
                            target: autoApplySwitch
                            property: "checked"
                            value: settingsController.autoApplyOnStartup
                            restoreMode: Binding.RestoreBindingOrValue
                        }
                    }

                    Switch {
                        id: networkSwitch
                        Kirigami.FormData.label: qsTr("Online features")
                        text: qsTr("Palette catalogue and editor theme stores")
                        onToggled: settingsController.networkEnabled = checked
                        Binding {
                            target: networkSwitch
                            property: "checked"
                            value: settingsController.networkEnabled
                            restoreMode: Binding.RestoreBindingOrValue
                        }
                    }

                    Switch {
                        id: minimizeSwitch
                        Kirigami.FormData.label: qsTr("Minimize to system tray")
                        onToggled: settingsController.minimizeToTray = checked
                        Binding {
                            target: minimizeSwitch
                            property: "checked"
                            value: settingsController.minimizeToTray
                            restoreMode: Binding.RestoreBindingOrValue
                        }
                    }

                    Switch {
                        id: notifySwitch
                        Kirigami.FormData.label: qsTr("Show notification on success")
                        onToggled: settingsController.notifyOnSuccess = checked
                        Binding {
                            target: notifySwitch
                            property: "checked"
                            value: settingsController.notifyOnSuccess
                            restoreMode: Binding.RestoreBindingOrValue
                        }
                    }

                }
            }
        }

        // ─── Quick Switch ───
        Kirigami.Card {
            Layout.fillWidth: true

            background: Rectangle {
                radius: Platform.Units.smallSpacing
                border.width: 1
                color: ThemeColors.cardBg(page.glassMode)
                border.color: ThemeColors.cardBorder(page.glassMode)
            }

            contentItem: ColumnLayout {
                spacing: Platform.Units.mediumSpacing

                Kirigami.Heading {
                    level: 2
                    text: qsTr("Quick Switch")
                    color: ThemeColors.fgColor(page.glassMode)
                }

                Text {
                    Layout.fillWidth: true
                    text: qsTr("Fullscreen theme switcher: a fast overlay with its own hotkey.")
                    color: ThemeColors.dimColorSoft(page.glassMode)
                    wrapMode: Text.WordWrap
                }

                Kirigami.FormLayout {
                    Layout.fillWidth: true

                    Switch {
                        id: quickSwitchEnabled
                        objectName: "quickSwitchEnabled"
                        Kirigami.FormData.label: qsTr("Enable Quick Switch")
                        enabled: !settingsController.quickSwitchShortcutBusy
                        onToggled: settingsController.quickSwitchEnabled = checked
                        Binding {
                            target: quickSwitchEnabled
                            property: "checked"
                            value: settingsController.quickSwitchEnabled
                            restoreMode: Binding.RestoreBindingOrValue
                        }
                    }

                    KQuickControls.KeySequenceItem {
                        id: quickSwitchHotkey
                        objectName: "quickSwitchHotkey"
                        Kirigami.FormData.label: qsTr("Hotkey")
                        keySequence: settingsController.quickSwitchHotkey
                        multiKeyShortcutsAllowed: false
                        showCancelButton: true
                        // Rust checks for a conflict without taking other apps' shortcuts.
                        checkForConflictsAgainst: 0
                        onKeySequenceModified: {
                            settingsController.recordQuickSwitchHotkey(keySequence)
                            keySequence = Qt.binding(() => settingsController.quickSwitchHotkey)
                        }
                        enabled: settingsController.quickSwitchEnabled
                                 && !settingsController.quickSwitchShortcutBusy
                    }

                    Label {
                        text: settingsController.quickSwitchShortcutError
                        visible: text.length > 0
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                    }

                    KQuickControls.KeySequenceItem {
                        id: wallpaperShortcut
                        Kirigami.FormData.label: qsTr("Wallpaper Quick Switch")
                        keySequence: settingsController.wallpaperQuickSwitchHotkey
                        multiKeyShortcutsAllowed: false
                        showCancelButton: true
                        checkForConflictsAgainst: 0
                        enabled: !settingsController.quickSwitchShortcutBusy
                        onKeySequenceModified: {
                            settingsController.recordWallpaperQuickSwitchHotkey(keySequence)
                            keySequence = Qt.binding(() => settingsController.wallpaperQuickSwitchHotkey)
                        }
                    }
                    Label {
                        visible: settingsController.wallpaperQuickSwitchConflict
                        text: qsTr("Meta+Shift+K is in use. Choose a shortcut for Wallpaper Quick Switch.")
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                    }

                    ComboBox {
                        id: quickSwitchShape
                        Kirigami.FormData.label: qsTr("Card shape")
                        model: [
                            qsTr("Rectangle"),
                            qsTr("Rounded rectangle"),
                            qsTr("Parallelogram"),
                        ]
                        currentIndex: ["rectangle", "rounded", "parallelogram"]
                                      .indexOf(settingsController.quickSwitchCardShape)
                        onActivated: settingsController.quickSwitchCardShape =
                            ["rectangle", "rounded", "parallelogram"][currentIndex]
                    }

                    ComboBox {
                        id: quickSwitchScale
                        Kirigami.FormData.label: qsTr("Card size")
                        model: [qsTr("Small"), qsTr("Normal"), qsTr("Large")]
                        currentIndex: settingsController.quickSwitchCardScale < 0.9 ? 0
                                      : settingsController.quickSwitchCardScale > 1.1 ? 2 : 1
                        onActivated: settingsController.quickSwitchCardScale =
                            [0.8, 1.0, 1.2][currentIndex]
                    }

                    Slider {
                        id: quickSwitchDim
                        Layout.fillWidth: true
                        from: 0.0
                        to: 1.0
                        stepSize: 0.05
                        value: settingsController.quickSwitchDim
                        onMoved: settingsController.quickSwitchDim = value
                        Binding {
                            target: quickSwitchDim
                            property: "value"
                            value: settingsController.quickSwitchDim
                            restoreMode: Binding.RestoreBindingOrValue
                        }
                        Kirigami.FormData.label: qsTr("Background dimming")
                    }

                    Switch {
                        id: quickSwitchGlow
                        Kirigami.FormData.label: qsTr("Border glow")
                        onToggled: settingsController.quickSwitchGlow = checked
                        Binding {
                            target: quickSwitchGlow
                            property: "checked"
                            value: settingsController.quickSwitchGlow
                            restoreMode: Binding.RestoreBindingOrValue
                        }
                    }

                    ComboBox {
                        id: quickSwitchSpeed
                        Kirigami.FormData.label: qsTr("Animation speed")
                        model: [qsTr("Fast"), qsTr("Standard"), qsTr("Smooth")]
                        currentIndex: ["fast", "standard", "smooth"]
                                      .indexOf(settingsController.quickSwitchAnimationSpeed)
                        onActivated: settingsController.quickSwitchAnimationSpeed =
                            ["fast", "standard", "smooth"][currentIndex]
                    }

                    Switch {
                        id: quickSwitchApplyAnimation
                        Kirigami.FormData.label: qsTr("Apply animation")
                        onToggled: settingsController.quickSwitchApplyAnimation = checked
                        Binding {
                            target: quickSwitchApplyAnimation
                            property: "checked"
                            value: settingsController.quickSwitchApplyAnimation
                            restoreMode: Binding.RestoreBindingOrValue
                        }
                    }

                    ComboBox {
                        id: quickSwitchReducedMotion
                        Kirigami.FormData.label: qsTr("Reduced motion")
                        model: [qsTr("Follow system"), qsTr("On"), qsTr("Off")]
                        currentIndex: ["system", "on", "off"]
                                      .indexOf(settingsController.quickSwitchReducedMotion)
                        onActivated: settingsController.quickSwitchReducedMotion =
                            ["system", "on", "off"][currentIndex]
                    }

                }

                AppButton {
                    Layout.fillWidth: true
                    text: qsTr("Preview")
                    icon.name: "view-preview"
                    onClicked: settingsController.previewQuickSwitch()
                }
            }
        }

        // ─── Actions ───
        Kirigami.Card {
            Layout.fillWidth: true

            background: Rectangle {
                radius: Platform.Units.smallSpacing
                border.width: 1
                color: ThemeColors.cardBg(page.glassMode)
                border.color: ThemeColors.cardBorder(page.glassMode)
            }

            contentItem: RowLayout {
                spacing: Platform.Units.mediumSpacing

                AppButton {
                    Layout.fillWidth: true
                    text: qsTr("Save Settings")
                    icon.name: "document-save"
                    highlighted: true
                    onClicked: settingsController.save()
                }

                AppButton {
                    Layout.fillWidth: true
                    text: qsTr("Reset to Defaults")
                    icon.name: "view-refresh"
                    onClicked: settingsController.resetToDefaults()
                }
            }
        }
    }
}
