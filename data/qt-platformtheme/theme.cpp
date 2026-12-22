#include <QtCore/QVariantMap>
#include <QtDBus/QDBusArgument>
#include <QtDBus/QDBusConnection>
#include <QtDBus/QDBusMessage>
#include <QtDBus/QDBusVariant>
#include <QtGui/QFont>
#include <QtGui/QPalette>
#include <QtWidgets/QApplication>
#include <qpa/qplatformthemeplugin.h>
#include <qpa/qwindowsysteminterface.h>
#if QT_VERSION >= QT_VERSION_CHECK(6, 0, 0)
#include <QtGui/private/qgenericunixtheme_p.h>
#else
#include <QtGui/private/qiconloader_p.h>
#include <QtThemeSupport/private/qgenericunixthemes_p.h>
#endif

static const QString service = QStringLiteral("org.freedesktop.impl.portal.desktop.malaysia.prefs");
static const QString path = QStringLiteral("/org/freedesktop/portal/desktop");
static const QString interface = QStringLiteral("org.freedesktop.impl.portal.Settings");
static const QString group = QStringLiteral("org.malaysia.qt");

class MalaysiaTheme : public QObject, public QGenericUnixTheme
{
    Q_OBJECT
public:
    MalaysiaTheme()
    {
        QDBusConnection::sessionBus().connect(QString(), path, interface, QStringLiteral("SettingChanged"), this,
                                              SLOT(settingChanged(QString, QString, QDBusVariant)));
        QDBusConnection::sessionBus().connect(QStringLiteral("org.malaysia.AgentInput"),
                                              QStringLiteral("/org/malaysia/WindowTint"),
                                              QStringLiteral("org.malaysia.WindowTint1"), QStringLiteral("Behind"),
                                              this, SLOT(behind(uint, uint)));
        load();
    }

    const QPalette *palette(Palette type) const override
    {
        return type == SystemPalette && m_hasPalette ? &m_palette : QGenericUnixTheme::palette(type);
    }

    const QFont *font(Font type) const override
    {
        if (type == SystemFont && m_values.contains(QStringLiteral("font")))
            return &m_font;
        if (type == FixedFont && m_values.contains(QStringLiteral("fixed-font")))
            return &m_fixedFont;
        return QGenericUnixTheme::font(type);
    }

    QVariant themeHint(ThemeHint hint) const override
    {
        if (hint == SystemIconThemeName && m_values.contains(QStringLiteral("icon-theme")))
            return m_values.value(QStringLiteral("icon-theme"));
        if (hint == StyleNames && m_values.contains(QStringLiteral("style")))
            return QStringList{m_values.value(QStringLiteral("style")).toString()};
        return QGenericUnixTheme::themeHint(hint);
    }

#if QT_VERSION >= QT_VERSION_CHECK(6, 5, 0)
    Qt::ColorScheme colorScheme() const override
    {
        return Qt::ColorScheme(m_values.value(QStringLiteral("color-scheme")).toInt());
    }
#endif

private Q_SLOTS:
    void settingChanged(const QString &changedGroup, const QString &, const QDBusVariant &)
    {
        if (changedGroup == group)
            reload();
    }

    void behind(uint pid, uint rgb)
    {
        if (pid != QCoreApplication::applicationPid())
            return;
        m_key = QStringLiteral("theme-%1").arg(rgb, 6, 16, QLatin1Char('0'));
        reload();
    }

private:
    void reload()
    {
        load();
#if QT_VERSION >= QT_VERSION_CHECK(6, 0, 0)
        QWindowSystemInterface::handleThemeChange();
#else
        QIconLoader::instance()->updateSystemTheme();
        QWindowSystemInterface::handleThemeChange(nullptr);
#endif
        if (qobject_cast<QApplication *>(QCoreApplication::instance()))
            QApplication::setFont(m_font);
        else
            QGuiApplication::setFont(m_font);
    }

    void load()
    {
        QDBusMessage call = QDBusMessage::createMethodCall(service, path, interface, QStringLiteral("Read"));
        call << group << m_key;
        const QList<QVariant> reply = QDBusConnection::sessionBus().call(call).arguments();
        m_values = reply.isEmpty() ? QVariantMap()
                                   : qdbus_cast<QVariantMap>(reply.first().value<QDBusVariant>().variant());
        m_font = QFont(m_values.value(QStringLiteral("font")).toString());
        m_font.setPointSizeF(m_values.value(QStringLiteral("font-size")).toDouble());
        m_fixedFont = QFont(m_values.value(QStringLiteral("fixed-font")).toString());
        m_fixedFont.setPointSizeF(m_values.value(QStringLiteral("fixed-font-size")).toDouble());
        const QStringList groups[] = {m_values.value(QStringLiteral("active-colors")).toStringList(),
                                      m_values.value(QStringLiteral("inactive-colors")).toStringList(),
                                      m_values.value(QStringLiteral("disabled-colors")).toStringList()};
        const QPalette::ColorGroup colorGroups[] = {QPalette::Active, QPalette::Inactive, QPalette::Disabled};
        for (int index = 0; index < 3; ++index) {
            for (int role = 0; role < qMin(int(groups[index].size()), int(QPalette::NColorRoles)); ++role)
                m_palette.setColor(colorGroups[index], QPalette::ColorRole(role), QColor(groups[index].at(role)));
        }
        m_hasPalette = !groups[0].isEmpty();
    }

    QString m_key = QStringLiteral("theme");
    QVariantMap m_values;
    QPalette m_palette;
    QFont m_font{QString()};
    QFont m_fixedFont{QString()};
    bool m_hasPalette = false;
};

class MalaysiaThemePlugin : public QPlatformThemePlugin
{
    Q_OBJECT
    Q_PLUGIN_METADATA(IID QPlatformThemeFactoryInterface_iid FILE "malaysia.json")
public:
    QPlatformTheme *create(const QString &key, const QStringList &) override
    {
        return key.compare(QStringLiteral("malaysia"), Qt::CaseInsensitive) == 0 ? new MalaysiaTheme : nullptr;
    }
};

#include "theme.moc"
