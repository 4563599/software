package com.demo.cases;

// oneway：发出去就不等了，所以不会卡住对方
oneway interface IProgress {
    void onProgress(int percent);
}
