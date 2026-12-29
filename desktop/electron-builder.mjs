// Packages for macOS (DMG, ZIP for updates), Windows (NSIS, no administrator needed) and Linux (AppImage, deb, rpm).
// `node stage.mjs …` puts core, engines and chemistry into stage/ first; see docs/dev/packaging.md.
//
// Signing needs nothing but secrets: with CSC_LINK, CSC_KEY_PASSWORD and APPLE_API_KEY, APPLE_API_KEY_ID, APPLE_API_ISSUER
// the Mac app is signed and notarised, with WIN_CSC_LINK and WIN_CSC_KEY_PASSWORD the Windows installer is signed.
// Without them the Mac app gets a signature of its own making ("ad hoc"), without which it would not run at all.
import { existsSync } from "node:fs";
import { join } from "node:path";

for (const name of ["CSC_LINK", "WIN_CSC_LINK", "APPLE_API_KEY"]) if (!process.env[name]) delete process.env[name];
const apple = Boolean(process.env["CSC_LINK"]);

const PROJECT = "io.github.steinbeck.ailsadesk.project";
/** Opened by the app if somebody chooses it; the app never makes itself the usual program for these. */
const DATA = ["jdx", "dx", "jcamp", "jdf", "nmrml", "zip"];

/** File type and icon of our projects, for the packages that install something on Linux. */
const PROJECT_TYPE = [
  "--exclude=usr/share/mime/packages/ailsa-desk.xml",
  `${join(import.meta.dirname, "linux/ailsa-desk-project.xml")}=/usr/share/mime/packages/ailsa-desk-project.xml`,
  ...[16, 24, 32, 48, 64, 128, 256].map(
    n =>
      `${join(import.meta.dirname, `linux/icons/${n}.png`)}=/usr/share/icons/hicolor/${n}x${n}/mimetypes/application-x-ailsa-desk-project.png`,
  ),
];

const RESOURCES = [
  { from: "stage", to: "." },
  { from: "../resources/example", to: "example" },
  { from: "../LICENSE", to: "LICENSE.txt" },
  { from: "../NOTICE", to: "NOTICE.txt" },
];
// electron-builder only warns when something is missing, and packs an app without it.
for (const { from } of [...RESOURCES, { from: "stage/licences.json" }, { from: "../ui/dist/index.html" }])
  if (!existsSync(join(import.meta.dirname, from))) throw new Error(`${from} is missing, see docs/dev/packaging.md`);

export default {
  appId: "io.github.steinbeck.ailsadesk",
  productName: "Ailsa-Desk",
  copyright: "The Ailsa-Desk contributors, MIT licence",
  directories: { output: "dist", buildResources: "icons" },
  files: ["out/**", "package.json", { from: "../ui/dist", to: "out/page" }],
  extraResources: RESOURCES,
  artifactName: "Ailsa-Desk-${version}-${os}-${arch}.${ext}",
  electronLanguages: ["en", "de"],
  electronFuses: {
    runAsNode: false,
    enableNodeOptionsEnvironmentVariable: false,
    enableNodeCliInspectArguments: false,
    enableCookieEncryption: false,
    enableEmbeddedAsarIntegrityValidation: true,
    onlyLoadAppFromAsar: true,
    grantFileProtocolExtraPrivileges: false,
    resetAdHocDarwinSignature: true,
  },
  // This runtime starts on systems without FUSE 2, which current distributions no longer install.
  toolsets: { appimage: "1.0.3" },
  publish: null,
  npmRebuild: false,
  mac: {
    icon: "icons/icon.icns",
    category: "public.app-category.education",
    target: ["dmg", "zip"],
    minimumSystemVersion: "14.0",
    // The engines bring a signature of the linker. Signing them again would change nothing but their checksums, and they would no
    // longer be the files that engines/SOURCES.json names. With a certificate Apple wants all programs signed by it; then the
    // list needs another answer, and check-engines.mjs will say so.
    ...(apple ? {} : { identity: "-", signIgnore: ["/Contents/Resources/engines/bin/"] }),
    hardenedRuntime: apple,
    notarize: apple && Boolean(process.env["APPLE_API_KEY"]),
    extraResources: [{ from: "icons/project.icns", to: "project.icns" }],
    extendInfo: {
      // Electron's template asks for all of this in advance. The app needs none of it.
      NSCameraUsageDescription: null,
      NSMicrophoneUsageDescription: null,
      NSAudioCaptureUsageDescription: null,
      NSBluetoothAlwaysUsageDescription: null,
      NSBluetoothPeripheralUsageDescription: null,
      NSAppTransportSecurity: { NSAllowsArbitraryLoads: false },
      NSHumanReadableCopyright: "The Ailsa-Desk contributors, MIT licence",
      CFBundleDocumentTypes: [
        {
          CFBundleTypeName: "Ailsa-Desk Project",
          CFBundleTypeRole: "Editor",
          CFBundleTypeIconFile: "project.icns",
          LSHandlerRank: "Owner",
          LSItemContentTypes: [PROJECT],
        },
        {
          CFBundleTypeName: "Spectra",
          CFBundleTypeRole: "Viewer",
          LSHandlerRank: "Alternate",
          LSItemContentTypes: ["public.folder", "public.zip-archive"],
        },
        {
          CFBundleTypeName: "Spectra",
          CFBundleTypeRole: "Viewer",
          LSHandlerRank: "Alternate",
          CFBundleTypeExtensions: DATA.filter(e => e !== "zip"),
        },
      ],
      UTExportedTypeDeclarations: [
        {
          UTTypeIdentifier: PROJECT,
          UTTypeDescription: "Ailsa-Desk Project",
          UTTypeConformsTo: ["public.data", "public.content"],
          UTTypeIconFile: "project.icns",
          UTTypeTagSpecification: { "public.filename-extension": ["ailsadesk"] },
        },
      ],
    },
  },
  dmg: { title: "Ailsa-Desk ${version}" },
  win: {
    icon: "icons/icon.ico",
    target: ["nsis"],
    // The Explorer shows the description as the type of the file.
    fileAssociations: [
      { ext: "ailsadesk", name: "Ailsa-Desk Project", description: "Ailsa-Desk project", icon: "icons/project.ico" },
    ],
  },
  nsis: {
    oneClick: true,
    perMachine: false,
    include: "windows/installer.nsh",
    // Projects without a name live there; removing the app must not take them along.
    deleteAppDataOnUninstall: false,
  },
  linux: {
    icon: "icons/icon-512.png",
    target: ["AppImage", "deb", "rpm"],
    category: "Science;Chemistry;Education",
    executableName: "ailsa-desk",
    synopsis: "Structure elucidation from NMR data",
    syncDesktopName: true,
    fileAssociations: [{ ext: "ailsadesk", name: "Ailsa-Desk project", mimeType: "application/x-ailsa-desk-project" }],
    mimeTypes: ["chemical/x-jcamp-dx"],
  },
  // An AppImage installs nothing, so its projects keep the ordinary icon of a document.
  deb: { packageCategory: "science", fpm: PROJECT_TYPE },
  rpm: {
    fpm: [
      // Links by build id belong to whoever brings the program. Every app with the same Electron would bring the same ones, and
      // rpm refuses to install two packages with one file.
      "--rpm-rpmbuild-define=_build_id_links none",
      // The folder itself, or it stays behind, empty, when the app is removed.
      "--directories=/opt/Ailsa-Desk",
      ...PROJECT_TYPE,
    ],
  },
};
