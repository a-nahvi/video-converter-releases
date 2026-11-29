function Get-ReleasePackages([string]$Version) {
    @(
        @{ Target = 'windows-x86_64'; Suffix = 'windows-x64-setup.exe'; Label = 'Windows x64 · Install or upgrade' }
        @{ Target = 'linux-x86_64-appimage'; Suffix = 'linux-x64.AppImage'; Label = 'Linux x64 · AppImage (portable)' }
        @{ Target = 'linux-x86_64-deb'; Suffix = 'linux-x64.deb'; Label = 'Linux x64 · DEB (Ubuntu and Debian)' }
        @{ Target = 'linux-x86_64-rpm'; Suffix = 'linux-x64.rpm'; Label = 'Linux x64 · RPM (Fedora)' }
    ) | ForEach-Object {
        [pscustomobject]@{
            Target = $_.Target
            Name = "VideoConverter-$Version-$($_.Suffix)"
            Label = $_.Label
        }
    }
}
