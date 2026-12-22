TEMPLATE = lib
TARGET = malaysia
CONFIG += plugin
QT += gui-private dbus widgets
equals(QT_MAJOR_VERSION, 5): QT += theme_support-private
SOURCES = theme.cpp
OTHER_FILES = malaysia.json
