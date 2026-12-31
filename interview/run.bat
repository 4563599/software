@echo off
setlocal
set "JDK=%JAVA_HOME%"
if not exist "%JDK%\bin\jshell.exe" set "JDK=D:\tools\java\java17"
if not exist "%JDK%\bin\jshell.exe" set "JDK=D:\tools\android\Android Studio\jbr"
if not exist "%JDK%\bin\java.exe" (
  echo JDK 17 or newer not found. Please set JAVA_HOME.
  exit /b 1
)
"%JDK%\bin\java.exe" -Xmx64m -XX:TieredStopAtLevel=1 -Dfile.encoding=UTF-8 "%~dp0tools\Run.java" "%~dp0." %*
if "%~1"=="" pause
