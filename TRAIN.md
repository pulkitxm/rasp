#853 IN
#857 IN
#862 CLOSE superseded by 9198b0dd9 it was merged into main on its own while this train was tested
#863 IN
#868 IN
#870 IN

The five that are left are merged and pushed. main moved during the work (#360, #783, #816, #848, #886, #862), so main is merged into train-04 too. #783 already held the first step of #853; train-04 keeps the later version of #853. #886 rewrote part of the SQL check that #870 changes; both are combined. #816 and #868 both refuse a file in the place of a staged folder; one check with the wording of main is left.
fmt, clippy, the test suite and the site build pass; the doc tests and the speed comparison of CI are running.
