package main

import "testing"

func TestSemverCompareAutoFarmNRB(t *testing.T) {
	v107, ok := parseSemverKey("v1.0.7")
	if !ok || !isSupportedMinVer(v107) {
		t.Fatalf("v1.0.7 must be valid")
	}
	v108b, ok := parseSemverKey("v1.0.8-beta")
	if !ok || !isSemverNewer(v108b, v107) {
		t.Fatalf("v1.0.8-beta must be newer than v1.0.7")
	}
	v108, ok := parseSemverKey("v1.0.8")
	if !ok || !isSemverNewer(v108, v108b) {
		t.Fatalf("stable v1.0.8 must be newer than v1.0.8-beta")
	}
}

func TestParsePortalBootstrapUpdateAutoFarmNRB(t *testing.T) {
	raw := []byte(`{
	  "tools": [
	    {
	      "id": "auto-farm-nrb",
	      "latestVersion": "v1.0.8",
	      "latestAsset": { "downloadUrl": "https://github.com/Vhju0404/modx-autofarmnrb/releases/download/v1.0.8/ModX_HTeam_AutoFarmNRB_v108_Public.zip", "sizeMB": 48.2 },
	      "releases": [
	        { "tag": "v1.0.7", "asset": { "downloadUrl": "https://github.com/Vhju0404/modx-autofarmnrb/releases/download/v1.0.7/old.zip", "sizeMB": 47.9 } }
	      ]
	    }
	  ]
	}`)
	tag, dlURL, sizeMB, _, ok := parsePortalBootstrapUpdate(raw)
	if !ok || tag != "v1.0.8" || sizeMB != "48.20 MB" {
		t.Fatalf("unexpected parse result: ok=%v tag=%q size=%q url=%q", ok, tag, sizeMB, dlURL)
	}
}
