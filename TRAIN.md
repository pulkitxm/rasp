#853 IN
#857 IN
#862 CLOSE superseded by 9198b0dd9 it was merged into main on its own while this train was tested
#863 IN
#868 IN
#870 IN

All six are merged and pushed. main moved during the work (#360, #783, #816, #848, #886), so main is merged into train-04 too. #783 already held the first step of #853; train-04 keeps the later version of #853. #886 rewrote part of the SQL check that #870 changes; both are combined.
fmt passes; clippy and the whole test suite run again on the merged state.
