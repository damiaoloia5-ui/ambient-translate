@echo off
rem Build the ct2-worker exe + ct2-host DLL against the runtime-data SDK.
call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1
set AMBIENT_CT2_SDK=%~dp0..\..\..\runtime-data\ct2-sdk
cd /d "%~dp0build"
cmake -G "Visual Studio 17 2022" -A x64 .. || exit /b 1
cmake --build . --config Release || exit /b 1
rem Copy runtime DLLs next to the artifacts so they run standalone.
copy /y "%~dp0..\..\..\runtime-data\p2-tools-venv\Lib\site-packages\ctranslate2\*.dll" Release\ >nul
echo BUILD_OK
