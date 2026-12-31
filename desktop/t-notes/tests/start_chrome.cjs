// Starts Chrome for the tests. With a new profile, as every test has, Chrome and Edge try to sign in to Windows with an
// empty password to see whether there is one (https://issues.chromium.org/issues/541310282). Windows counts that as a
// wrong password: ten of them within ten minutes and the account is locked. The first feature here is what does it.
const {chromium}=require('playwright');
// Chrome only goes by the last switch of this kind, so those that Playwright 1.62 turns off are named again.
const OFF=['AutofillAiWalletPrivatePasses',
 'AvoidUnnecessaryBeforeUnloadCheckSync','BoundaryEventDispatchTracksNodeRemoval','DestroyProfileOnBrowserClose',
 'DialMediaRouteProvider','GlobalMediaControls','HttpsUpgrades','LensOverlay','MediaRouter','PaintHolding',
 'ThirdPartyStoragePartitioning','BlockOriginHeaderModificationOnRedirect','Translate','AutoDeElevate','OptimizationHints',
 'msForceBrowserSignIn','msEdgeUpdateLaunchServicesPreferredVersion'];
module.exports=()=>chromium.launch({headless:true,channel:'chrome',args:['--disable-features='+OFF.join(',')]});
