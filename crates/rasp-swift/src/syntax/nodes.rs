use crate::syntax::{define_getter, define_node_struct, define_nodes};

define_nodes! {
    expr ExprSyntax {
        ArrayExpr ArrayExprSyntax {
            left_square LEFT_SQUARE 0 TokenSyntax required;
            elements ELEMENTS 1 ArrayElementListSyntax required;
            right_square RIGHT_SQUARE 2 TokenSyntax required;
        }
        ArrowExpr ArrowExprSyntax {
            effect_specifiers EFFECT_SPECIFIERS 0 TypeEffectSpecifiersSyntax optional;
            arrow ARROW 1 TokenSyntax required;
        }
        AsExpr AsExprSyntax {
            expression EXPRESSION 0 ExprSyntax required;
            as_keyword AS_KEYWORD 1 TokenSyntax required;
            question_or_exclamation_mark QUESTION_OR_EXCLAMATION_MARK 2 TokenSyntax optional;
            type_ TYPE 3 TypeSyntax required;
        }
        AssignmentExpr AssignmentExprSyntax {
            equal EQUAL 0 TokenSyntax required;
        }
        AwaitExpr AwaitExprSyntax {
            await_keyword AWAIT_KEYWORD 0 TokenSyntax required;
            expression EXPRESSION 1 ExprSyntax required;
        }
        BinaryOperatorExpr BinaryOperatorExprSyntax {
            operator OPERATOR 0 TokenSyntax required;
        }
        BooleanLiteralExpr BooleanLiteralExprSyntax {
            literal LITERAL 0 TokenSyntax required;
        }
        BorrowExpr BorrowExprSyntax {
            borrow_keyword BORROW_KEYWORD 0 TokenSyntax required;
            expression EXPRESSION 1 ExprSyntax required;
        }
        CanImportExpr CanImportExprSyntax {
            can_import_keyword CAN_IMPORT_KEYWORD 0 TokenSyntax required;
            left_paren LEFT_PAREN 1 TokenSyntax required;
            import_path IMPORT_PATH 2 TokenSyntax required;
            version_info VERSION_INFO 3 CanImportVersionInfoSyntax optional;
            right_paren RIGHT_PAREN 4 TokenSyntax required;
        }
        CanImportVersionInfo CanImportVersionInfoSyntax {
            comma COMMA 0 TokenSyntax required;
            label LABEL 1 TokenSyntax required;
            colon COLON 2 TokenSyntax required;
            version VERSION 3 VersionTupleSyntax required;
        }
        ClosureExpr ClosureExprSyntax {
            left_brace LEFT_BRACE 0 TokenSyntax required;
            signature SIGNATURE 1 ClosureSignatureSyntax optional;
            statements STATEMENTS 2 CodeBlockItemListSyntax required;
            right_brace RIGHT_BRACE 3 TokenSyntax required;
        }
        ConsumeExpr ConsumeExprSyntax {
            consume_keyword CONSUME_KEYWORD 0 TokenSyntax required;
            expression EXPRESSION 1 ExprSyntax required;
        }
        CopyExpr CopyExprSyntax {
            copy_keyword COPY_KEYWORD 0 TokenSyntax required;
            expression EXPRESSION 1 ExprSyntax required;
        }
        DeclReferenceExpr DeclReferenceExprSyntax {
            module_selector MODULE_SELECTOR 0 ModuleSelectorSyntax optional;
            base_name BASE_NAME 1 TokenSyntax required;
            argument_names ARGUMENT_NAMES 2 DeclNameArgumentsSyntax optional;
        }
        DictionaryExpr DictionaryExprSyntax {
            left_square LEFT_SQUARE 0 TokenSyntax required;
            content CONTENT 1 Syntax required;
            right_square RIGHT_SQUARE 2 TokenSyntax required;
        }
        DiscardAssignmentExpr DiscardAssignmentExprSyntax {
            wildcard WILDCARD 0 TokenSyntax required;
        }
        DoExpr DoExprSyntax {
            do_keyword DO_KEYWORD 0 TokenSyntax required;
            body BODY 1 CodeBlockSyntax required;
            catch_clauses CATCH_CLAUSES 2 CatchClauseListSyntax required;
        }
        EditorPlaceholderExpr EditorPlaceholderExprSyntax {
            placeholder PLACEHOLDER 0 TokenSyntax required;
        }
        FloatLiteralExpr FloatLiteralExprSyntax {
            literal LITERAL 0 TokenSyntax required;
        }
        ForceUnwrapExpr ForceUnwrapExprSyntax {
            expression EXPRESSION 0 ExprSyntax required;
            exclamation_mark EXCLAMATION_MARK 1 TokenSyntax required;
        }
        FunctionCallExpr FunctionCallExprSyntax {
            called_expression CALLED_EXPRESSION 0 ExprSyntax required;
            left_paren LEFT_PAREN 1 TokenSyntax optional;
            arguments ARGUMENTS 2 LabeledExprListSyntax required;
            right_paren RIGHT_PAREN 3 TokenSyntax optional;
            trailing_closure TRAILING_CLOSURE 4 ClosureExprSyntax optional;
            additional_trailing_closures ADDITIONAL_TRAILING_CLOSURES 5 MultipleTrailingClosureElementListSyntax required;
        }
        GenericSpecializationExpr GenericSpecializationExprSyntax {
            expression EXPRESSION 0 ExprSyntax required;
            generic_argument_clause GENERIC_ARGUMENT_CLAUSE 1 GenericArgumentClauseSyntax required;
        }
        IfExpr IfExprSyntax {
            if_keyword IF_KEYWORD 0 TokenSyntax required;
            conditions CONDITIONS 1 ConditionElementListSyntax required;
            body BODY 2 CodeBlockSyntax required;
            else_keyword ELSE_KEYWORD 3 TokenSyntax optional;
            else_body ELSE_BODY 4 Syntax optional;
        }
        InfixOperatorExpr InfixOperatorExprSyntax {
            left_operand LEFT_OPERAND 0 ExprSyntax required;
            operator OPERATOR 1 ExprSyntax required;
            right_operand RIGHT_OPERAND 2 ExprSyntax required;
        }
        InOutExpr InOutExprSyntax {
            ampersand AMPERSAND 0 TokenSyntax required;
            expression EXPRESSION 1 ExprSyntax required;
        }
        IntegerLiteralExpr IntegerLiteralExprSyntax {
            literal LITERAL 0 TokenSyntax required;
        }
        IsExpr IsExprSyntax {
            expression EXPRESSION 0 ExprSyntax required;
            is_keyword IS_KEYWORD 1 TokenSyntax required;
            type_ TYPE 2 TypeSyntax required;
        }
        KeyPathExpr KeyPathExprSyntax {
            backslash BACKSLASH 0 TokenSyntax required;
            root ROOT 1 TypeSyntax optional;
            components COMPONENTS 2 KeyPathComponentListSyntax required;
        }
        MacroExpansionExpr MacroExpansionExprSyntax {
            pound POUND 0 TokenSyntax required;
            module_selector MODULE_SELECTOR 1 ModuleSelectorSyntax optional;
            macro_name MACRO_NAME 2 TokenSyntax required;
            generic_argument_clause GENERIC_ARGUMENT_CLAUSE 3 GenericArgumentClauseSyntax optional;
            left_paren LEFT_PAREN 4 TokenSyntax optional;
            arguments ARGUMENTS 5 LabeledExprListSyntax required;
            right_paren RIGHT_PAREN 6 TokenSyntax optional;
            trailing_closure TRAILING_CLOSURE 7 ClosureExprSyntax optional;
            additional_trailing_closures ADDITIONAL_TRAILING_CLOSURES 8 MultipleTrailingClosureElementListSyntax required;
        }
        MemberAccessExpr MemberAccessExprSyntax {
            base BASE 0 ExprSyntax optional;
            period PERIOD 1 TokenSyntax required;
            decl_name DECL_NAME 2 DeclReferenceExprSyntax required;
        }
        MissingExpr MissingExprSyntax {
            placeholder PLACEHOLDER 0 TokenSyntax required;
        }
        NilLiteralExpr NilLiteralExprSyntax {
            nil_keyword NIL_KEYWORD 0 TokenSyntax required;
        }
        OptionalChainingExpr OptionalChainingExprSyntax {
            expression EXPRESSION 0 ExprSyntax required;
            question_mark QUESTION_MARK 1 TokenSyntax required;
        }
        PackElementExpr PackElementExprSyntax {
            each_keyword EACH_KEYWORD 0 TokenSyntax required;
            pack PACK 1 ExprSyntax required;
        }
        PackExpansionExpr PackExpansionExprSyntax {
            repeat_keyword REPEAT_KEYWORD 0 TokenSyntax required;
            repetition_pattern REPETITION_PATTERN 1 ExprSyntax required;
        }
        PatternExpr PatternExprSyntax {
            pattern PATTERN 0 PatternSyntax required;
        }
        PostfixIfConfigExpr PostfixIfConfigExprSyntax {
            base BASE 0 ExprSyntax optional;
            config CONFIG 1 IfConfigDeclSyntax required;
        }
        PostfixOperatorExpr PostfixOperatorExprSyntax {
            expression EXPRESSION 0 ExprSyntax required;
            operator OPERATOR 1 TokenSyntax required;
        }
        PrefixOperatorExpr PrefixOperatorExprSyntax {
            operator OPERATOR 0 TokenSyntax required;
            expression EXPRESSION 1 ExprSyntax required;
        }
        RegexLiteralExpr RegexLiteralExprSyntax {
            opening_pounds OPENING_POUNDS 0 TokenSyntax optional;
            opening_slash OPENING_SLASH 1 TokenSyntax required;
            regex REGEX 2 TokenSyntax required;
            closing_slash CLOSING_SLASH 3 TokenSyntax required;
            closing_pounds CLOSING_POUNDS 4 TokenSyntax optional;
        }
        SequenceExpr SequenceExprSyntax {
            elements ELEMENTS 0 ExprListSyntax required;
        }
        SimpleStringLiteralExpr SimpleStringLiteralExprSyntax {
            opening_quote OPENING_QUOTE 0 TokenSyntax required;
            segments SEGMENTS 1 SimpleStringLiteralSegmentListSyntax required;
            closing_quote CLOSING_QUOTE 2 TokenSyntax required;
        }
        StringLiteralExpr StringLiteralExprSyntax {
            opening_pounds OPENING_POUNDS 0 TokenSyntax optional;
            opening_quote OPENING_QUOTE 1 TokenSyntax required;
            segments SEGMENTS 2 StringLiteralSegmentListSyntax required;
            closing_quote CLOSING_QUOTE 3 TokenSyntax required;
            closing_pounds CLOSING_POUNDS 4 TokenSyntax optional;
        }
        SubscriptCallExpr SubscriptCallExprSyntax {
            called_expression CALLED_EXPRESSION 0 ExprSyntax required;
            left_square LEFT_SQUARE 1 TokenSyntax required;
            arguments ARGUMENTS 2 LabeledExprListSyntax required;
            right_square RIGHT_SQUARE 3 TokenSyntax required;
            trailing_closure TRAILING_CLOSURE 4 ClosureExprSyntax optional;
            additional_trailing_closures ADDITIONAL_TRAILING_CLOSURES 5 MultipleTrailingClosureElementListSyntax required;
        }
        SuperExpr SuperExprSyntax {
            super_keyword SUPER_KEYWORD 0 TokenSyntax required;
        }
        SwitchExpr SwitchExprSyntax {
            switch_keyword SWITCH_KEYWORD 0 TokenSyntax required;
            subject SUBJECT 1 ExprSyntax required;
            left_brace LEFT_BRACE 2 TokenSyntax required;
            cases CASES 3 SwitchCaseListSyntax required;
            right_brace RIGHT_BRACE 4 TokenSyntax required;
        }
        TernaryExpr TernaryExprSyntax {
            condition CONDITION 0 ExprSyntax required;
            question_mark QUESTION_MARK 1 TokenSyntax required;
            then_expression THEN_EXPRESSION 2 ExprSyntax required;
            colon COLON 3 TokenSyntax required;
            else_expression ELSE_EXPRESSION 4 ExprSyntax required;
        }
        TryExpr TryExprSyntax {
            try_keyword TRY_KEYWORD 0 TokenSyntax required;
            question_or_exclamation_mark QUESTION_OR_EXCLAMATION_MARK 1 TokenSyntax optional;
            expression EXPRESSION 2 ExprSyntax required;
        }
        TupleExpr TupleExprSyntax {
            left_paren LEFT_PAREN 0 TokenSyntax required;
            elements ELEMENTS 1 LabeledExprListSyntax required;
            right_paren RIGHT_PAREN 2 TokenSyntax required;
        }
        TypeExpr TypeExprSyntax {
            type_ TYPE 0 TypeSyntax required;
        }
        UnresolvedAsExpr UnresolvedAsExprSyntax {
            as_keyword AS_KEYWORD 0 TokenSyntax required;
            question_or_exclamation_mark QUESTION_OR_EXCLAMATION_MARK 1 TokenSyntax optional;
        }
        UnresolvedIsExpr UnresolvedIsExprSyntax {
            is_keyword IS_KEYWORD 0 TokenSyntax required;
        }
        UnresolvedTernaryExpr UnresolvedTernaryExprSyntax {
            question_mark QUESTION_MARK 0 TokenSyntax required;
            then_expression THEN_EXPRESSION 1 ExprSyntax required;
            colon COLON 2 TokenSyntax required;
        }
        UnsafeExpr UnsafeExprSyntax {
            unsafe_keyword UNSAFE_KEYWORD 0 TokenSyntax required;
            expression EXPRESSION 1 ExprSyntax required;
        }
    }
    decl DeclSyntax {
        AccessorDecl AccessorDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            accessor_specifier ACCESSOR_SPECIFIER 2 TokenSyntax required;
            parameters PARAMETERS 3 AccessorParametersSyntax optional;
            effect_specifiers EFFECT_SPECIFIERS 4 AccessorEffectSpecifiersSyntax optional;
            body BODY 5 CodeBlockSyntax optional;
        }
        ActorDecl ActorDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            actor_keyword ACTOR_KEYWORD 2 TokenSyntax required;
            name NAME 3 TokenSyntax required;
            generic_parameter_clause GENERIC_PARAMETER_CLAUSE 4 GenericParameterClauseSyntax optional;
            inheritance_clause INHERITANCE_CLAUSE 5 InheritanceClauseSyntax optional;
            generic_where_clause GENERIC_WHERE_CLAUSE 6 GenericWhereClauseSyntax optional;
            member_block MEMBER_BLOCK 7 MemberBlockSyntax required;
        }
        AssociatedTypeDecl AssociatedTypeDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            associatedtype_keyword ASSOCIATEDTYPE_KEYWORD 2 TokenSyntax required;
            name NAME 3 TokenSyntax required;
            inheritance_clause INHERITANCE_CLAUSE 4 InheritanceClauseSyntax optional;
            initializer INITIALIZER 5 TypeInitializerClauseSyntax optional;
            generic_where_clause GENERIC_WHERE_CLAUSE 6 GenericWhereClauseSyntax optional;
        }
        ClassDecl ClassDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            class_keyword CLASS_KEYWORD 2 TokenSyntax required;
            name NAME 3 TokenSyntax required;
            generic_parameter_clause GENERIC_PARAMETER_CLAUSE 4 GenericParameterClauseSyntax optional;
            inheritance_clause INHERITANCE_CLAUSE 5 InheritanceClauseSyntax optional;
            generic_where_clause GENERIC_WHERE_CLAUSE 6 GenericWhereClauseSyntax optional;
            member_block MEMBER_BLOCK 7 MemberBlockSyntax required;
        }
        DeinitializerDecl DeinitializerDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            deinit_keyword DEINIT_KEYWORD 2 TokenSyntax required;
            effect_specifiers EFFECT_SPECIFIERS 3 DeinitializerEffectSpecifiersSyntax optional;
            body BODY 4 CodeBlockSyntax optional;
        }
        EditorPlaceholderDecl EditorPlaceholderDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            placeholder PLACEHOLDER 2 TokenSyntax required;
        }
        EnumCaseDecl EnumCaseDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            case_keyword CASE_KEYWORD 2 TokenSyntax required;
            elements ELEMENTS 3 EnumCaseElementListSyntax required;
        }
        EnumDecl EnumDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            enum_keyword ENUM_KEYWORD 2 TokenSyntax required;
            name NAME 3 TokenSyntax required;
            generic_parameter_clause GENERIC_PARAMETER_CLAUSE 4 GenericParameterClauseSyntax optional;
            inheritance_clause INHERITANCE_CLAUSE 5 InheritanceClauseSyntax optional;
            generic_where_clause GENERIC_WHERE_CLAUSE 6 GenericWhereClauseSyntax optional;
            member_block MEMBER_BLOCK 7 MemberBlockSyntax required;
        }
        ExtensionDecl ExtensionDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            extension_keyword EXTENSION_KEYWORD 2 TokenSyntax required;
            extended_type EXTENDED_TYPE 3 TypeSyntax required;
            inheritance_clause INHERITANCE_CLAUSE 4 InheritanceClauseSyntax optional;
            generic_where_clause GENERIC_WHERE_CLAUSE 5 GenericWhereClauseSyntax optional;
            member_block MEMBER_BLOCK 6 MemberBlockSyntax required;
        }
        FunctionDecl FunctionDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            func_keyword FUNC_KEYWORD 2 TokenSyntax required;
            name NAME 3 TokenSyntax required;
            generic_parameter_clause GENERIC_PARAMETER_CLAUSE 4 GenericParameterClauseSyntax optional;
            signature SIGNATURE 5 FunctionSignatureSyntax required;
            generic_where_clause GENERIC_WHERE_CLAUSE 6 GenericWhereClauseSyntax optional;
            body BODY 7 CodeBlockSyntax optional;
        }
        IfConfigDecl IfConfigDeclSyntax {
            clauses CLAUSES 0 IfConfigClauseListSyntax required;
            pound_endif POUND_ENDIF 1 TokenSyntax required;
        }
        ImportDecl ImportDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            import_keyword IMPORT_KEYWORD 2 TokenSyntax required;
            import_kind_specifier IMPORT_KIND_SPECIFIER 3 TokenSyntax optional;
            path PATH 4 ImportPathComponentListSyntax required;
        }
        InitializerDecl InitializerDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            init_keyword INIT_KEYWORD 2 TokenSyntax required;
            optional_mark OPTIONAL_MARK 3 TokenSyntax optional;
            generic_parameter_clause GENERIC_PARAMETER_CLAUSE 4 GenericParameterClauseSyntax optional;
            signature SIGNATURE 5 FunctionSignatureSyntax required;
            generic_where_clause GENERIC_WHERE_CLAUSE 6 GenericWhereClauseSyntax optional;
            body BODY 7 CodeBlockSyntax optional;
        }
        MacroDecl MacroDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            macro_keyword MACRO_KEYWORD 2 TokenSyntax required;
            name NAME 3 TokenSyntax required;
            generic_parameter_clause GENERIC_PARAMETER_CLAUSE 4 GenericParameterClauseSyntax optional;
            signature SIGNATURE 5 FunctionSignatureSyntax required;
            definition DEFINITION 6 InitializerClauseSyntax optional;
            generic_where_clause GENERIC_WHERE_CLAUSE 7 GenericWhereClauseSyntax optional;
        }
        MacroExpansionDecl MacroExpansionDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            pound POUND 2 TokenSyntax required;
            module_selector MODULE_SELECTOR 3 ModuleSelectorSyntax optional;
            macro_name MACRO_NAME 4 TokenSyntax required;
            generic_argument_clause GENERIC_ARGUMENT_CLAUSE 5 GenericArgumentClauseSyntax optional;
            left_paren LEFT_PAREN 6 TokenSyntax optional;
            arguments ARGUMENTS 7 LabeledExprListSyntax required;
            right_paren RIGHT_PAREN 8 TokenSyntax optional;
            trailing_closure TRAILING_CLOSURE 9 ClosureExprSyntax optional;
            additional_trailing_closures ADDITIONAL_TRAILING_CLOSURES 10 MultipleTrailingClosureElementListSyntax required;
        }
        MissingDecl MissingDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            placeholder PLACEHOLDER 2 TokenSyntax required;
        }
        OperatorDecl OperatorDeclSyntax {
            fixity_specifier FIXITY_SPECIFIER 0 TokenSyntax required;
            operator_keyword OPERATOR_KEYWORD 1 TokenSyntax required;
            name NAME 2 TokenSyntax required;
            operator_precedence_and_types OPERATOR_PRECEDENCE_AND_TYPES 3 OperatorPrecedenceAndTypesSyntax optional;
        }
        PoundSourceLocation PoundSourceLocationSyntax {
            pound_source_location POUND_SOURCE_LOCATION 0 TokenSyntax required;
            left_paren LEFT_PAREN 1 TokenSyntax required;
            arguments ARGUMENTS 2 PoundSourceLocationArgumentsSyntax optional;
            right_paren RIGHT_PAREN 3 TokenSyntax required;
        }
        PrecedenceGroupDecl PrecedenceGroupDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            precedencegroup_keyword PRECEDENCEGROUP_KEYWORD 2 TokenSyntax required;
            name NAME 3 TokenSyntax required;
            left_brace LEFT_BRACE 4 TokenSyntax required;
            group_attributes GROUP_ATTRIBUTES 5 PrecedenceGroupAttributeListSyntax required;
            right_brace RIGHT_BRACE 6 TokenSyntax required;
        }
        ProtocolDecl ProtocolDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            protocol_keyword PROTOCOL_KEYWORD 2 TokenSyntax required;
            name NAME 3 TokenSyntax required;
            primary_associated_type_clause PRIMARY_ASSOCIATED_TYPE_CLAUSE 4 PrimaryAssociatedTypeClauseSyntax optional;
            inheritance_clause INHERITANCE_CLAUSE 5 InheritanceClauseSyntax optional;
            generic_where_clause GENERIC_WHERE_CLAUSE 6 GenericWhereClauseSyntax optional;
            member_block MEMBER_BLOCK 7 MemberBlockSyntax required;
        }
        StructDecl StructDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            struct_keyword STRUCT_KEYWORD 2 TokenSyntax required;
            name NAME 3 TokenSyntax required;
            generic_parameter_clause GENERIC_PARAMETER_CLAUSE 4 GenericParameterClauseSyntax optional;
            inheritance_clause INHERITANCE_CLAUSE 5 InheritanceClauseSyntax optional;
            generic_where_clause GENERIC_WHERE_CLAUSE 6 GenericWhereClauseSyntax optional;
            member_block MEMBER_BLOCK 7 MemberBlockSyntax required;
        }
        SubscriptDecl SubscriptDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            subscript_keyword SUBSCRIPT_KEYWORD 2 TokenSyntax required;
            generic_parameter_clause GENERIC_PARAMETER_CLAUSE 3 GenericParameterClauseSyntax optional;
            parameter_clause PARAMETER_CLAUSE 4 FunctionParameterClauseSyntax required;
            return_clause RETURN_CLAUSE 5 ReturnClauseSyntax required;
            generic_where_clause GENERIC_WHERE_CLAUSE 6 GenericWhereClauseSyntax optional;
            accessor_block ACCESSOR_BLOCK 7 AccessorBlockSyntax optional;
        }
        TypeAliasDecl TypeAliasDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            typealias_keyword TYPEALIAS_KEYWORD 2 TokenSyntax required;
            name NAME 3 TokenSyntax required;
            generic_parameter_clause GENERIC_PARAMETER_CLAUSE 4 GenericParameterClauseSyntax optional;
            initializer INITIALIZER 5 TypeInitializerClauseSyntax required;
            generic_where_clause GENERIC_WHERE_CLAUSE 6 GenericWhereClauseSyntax optional;
        }
        UnexpectedCodeDecl UnexpectedCodeDeclSyntax {
            unexpected_code UNEXPECTED_CODE 0 UnexpectedNodesSyntax required;
        }
        UsingDecl UsingDeclSyntax {
            using_keyword USING_KEYWORD 0 TokenSyntax required;
            specifier SPECIFIER 1 Syntax required;
        }
        VariableDecl VariableDeclSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            binding_specifier BINDING_SPECIFIER 2 TokenSyntax required;
            bindings BINDINGS 3 PatternBindingListSyntax required;
        }
    }
    stmt StmtSyntax {
        BreakStmt BreakStmtSyntax {
            break_keyword BREAK_KEYWORD 0 TokenSyntax required;
            label LABEL 1 TokenSyntax optional;
        }
        ContinueStmt ContinueStmtSyntax {
            continue_keyword CONTINUE_KEYWORD 0 TokenSyntax required;
            label LABEL 1 TokenSyntax optional;
        }
        DeferStmt DeferStmtSyntax {
            defer_keyword DEFER_KEYWORD 0 TokenSyntax required;
            body BODY 1 CodeBlockSyntax required;
        }
        DiscardStmt DiscardStmtSyntax {
            discard_keyword DISCARD_KEYWORD 0 TokenSyntax required;
            expression EXPRESSION 1 ExprSyntax required;
        }
        DoStmt DoStmtSyntax {
            do_keyword DO_KEYWORD 0 TokenSyntax required;
            throws_clause THROWS_CLAUSE 1 ThrowsClauseSyntax optional;
            body BODY 2 CodeBlockSyntax required;
            catch_clauses CATCH_CLAUSES 3 CatchClauseListSyntax required;
        }
        ExpressionStmt ExpressionStmtSyntax {
            expression EXPRESSION 0 ExprSyntax required;
        }
        FallThroughStmt FallThroughStmtSyntax {
            fallthrough_keyword FALLTHROUGH_KEYWORD 0 TokenSyntax required;
        }
        ForStmt ForStmtSyntax {
            for_keyword FOR_KEYWORD 0 TokenSyntax required;
            try_keyword TRY_KEYWORD 1 TokenSyntax optional;
            await_keyword AWAIT_KEYWORD 2 TokenSyntax optional;
            unsafe_keyword UNSAFE_KEYWORD 3 TokenSyntax optional;
            case_keyword CASE_KEYWORD 4 TokenSyntax optional;
            pattern PATTERN 5 PatternSyntax required;
            type_annotation TYPE_ANNOTATION 6 TypeAnnotationSyntax optional;
            in_keyword IN_KEYWORD 7 TokenSyntax required;
            sequence SEQUENCE 8 ExprSyntax required;
            where_clause WHERE_CLAUSE 9 WhereClauseSyntax optional;
            body BODY 10 CodeBlockSyntax required;
        }
        GuardStmt GuardStmtSyntax {
            guard_keyword GUARD_KEYWORD 0 TokenSyntax required;
            conditions CONDITIONS 1 ConditionElementListSyntax required;
            else_keyword ELSE_KEYWORD 2 TokenSyntax required;
            body BODY 3 CodeBlockSyntax required;
        }
        LabeledStmt LabeledStmtSyntax {
            label LABEL 0 TokenSyntax required;
            colon COLON 1 TokenSyntax required;
            statement STATEMENT 2 StmtSyntax required;
        }
        MissingStmt MissingStmtSyntax {
            placeholder PLACEHOLDER 0 TokenSyntax required;
        }
        RepeatStmt RepeatStmtSyntax {
            repeat_keyword REPEAT_KEYWORD 0 TokenSyntax required;
            body BODY 1 CodeBlockSyntax required;
            while_keyword WHILE_KEYWORD 2 TokenSyntax required;
            condition CONDITION 3 ExprSyntax required;
        }
        ReturnStmt ReturnStmtSyntax {
            return_keyword RETURN_KEYWORD 0 TokenSyntax required;
            expression EXPRESSION 1 ExprSyntax optional;
        }
        ThenStmt ThenStmtSyntax {
            then_keyword THEN_KEYWORD 0 TokenSyntax required;
            expression EXPRESSION 1 ExprSyntax required;
        }
        ThrowStmt ThrowStmtSyntax {
            throw_keyword THROW_KEYWORD 0 TokenSyntax required;
            expression EXPRESSION 1 ExprSyntax required;
        }
        WhileStmt WhileStmtSyntax {
            while_keyword WHILE_KEYWORD 0 TokenSyntax required;
            conditions CONDITIONS 1 ConditionElementListSyntax required;
            body BODY 2 CodeBlockSyntax required;
        }
        YieldStmt YieldStmtSyntax {
            yield_keyword YIELD_KEYWORD 0 TokenSyntax required;
            yielded_expressions YIELDED_EXPRESSIONS 1 Syntax required;
        }
    }
    type_ TypeSyntax {
        ArrayType ArrayTypeSyntax {
            left_square LEFT_SQUARE 0 TokenSyntax required;
            element ELEMENT 1 TypeSyntax required;
            right_square RIGHT_SQUARE 2 TokenSyntax required;
        }
        AttributedType AttributedTypeSyntax {
            specifiers SPECIFIERS 0 TypeSpecifierListSyntax required;
            attributes ATTRIBUTES 1 AttributeListSyntax required;
            late_specifiers LATE_SPECIFIERS 2 TypeSpecifierListSyntax required;
            base_type BASE_TYPE 3 TypeSyntax required;
        }
        ClassRestrictionType ClassRestrictionTypeSyntax {
            class_keyword CLASS_KEYWORD 0 TokenSyntax required;
        }
        CompositionType CompositionTypeSyntax {
            elements ELEMENTS 0 CompositionTypeElementListSyntax required;
        }
        DictionaryType DictionaryTypeSyntax {
            left_square LEFT_SQUARE 0 TokenSyntax required;
            key KEY 1 TypeSyntax required;
            colon COLON 2 TokenSyntax required;
            value VALUE 3 TypeSyntax required;
            right_square RIGHT_SQUARE 4 TokenSyntax required;
        }
        FunctionType FunctionTypeSyntax {
            left_paren LEFT_PAREN 0 TokenSyntax required;
            parameters PARAMETERS 1 TupleTypeElementListSyntax required;
            right_paren RIGHT_PAREN 2 TokenSyntax required;
            effect_specifiers EFFECT_SPECIFIERS 3 TypeEffectSpecifiersSyntax optional;
            return_clause RETURN_CLAUSE 4 ReturnClauseSyntax required;
        }
        IdentifierType IdentifierTypeSyntax {
            module_selector MODULE_SELECTOR 0 ModuleSelectorSyntax optional;
            name NAME 1 TokenSyntax required;
            generic_argument_clause GENERIC_ARGUMENT_CLAUSE 2 GenericArgumentClauseSyntax optional;
        }
        ImplicitlyUnwrappedOptionalType ImplicitlyUnwrappedOptionalTypeSyntax {
            wrapped_type WRAPPED_TYPE 0 TypeSyntax required;
            exclamation_mark EXCLAMATION_MARK 1 TokenSyntax required;
        }
        InlineArrayType InlineArrayTypeSyntax {
            left_square LEFT_SQUARE 0 TokenSyntax required;
            count COUNT 1 GenericArgumentSyntax required;
            separator SEPARATOR 2 TokenSyntax required;
            element ELEMENT 3 GenericArgumentSyntax required;
            right_square RIGHT_SQUARE 4 TokenSyntax required;
        }
        MemberType MemberTypeSyntax {
            base_type BASE_TYPE 0 TypeSyntax required;
            period PERIOD 1 TokenSyntax required;
            module_selector MODULE_SELECTOR 2 ModuleSelectorSyntax optional;
            name NAME 3 TokenSyntax required;
            generic_argument_clause GENERIC_ARGUMENT_CLAUSE 4 GenericArgumentClauseSyntax optional;
        }
        MetatypeType MetatypeTypeSyntax {
            base_type BASE_TYPE 0 TypeSyntax required;
            period PERIOD 1 TokenSyntax required;
            metatype_specifier METATYPE_SPECIFIER 2 TokenSyntax required;
        }
        MissingType MissingTypeSyntax {
            placeholder PLACEHOLDER 0 TokenSyntax required;
        }
        NamedOpaqueReturnType NamedOpaqueReturnTypeSyntax {
            generic_parameter_clause GENERIC_PARAMETER_CLAUSE 0 GenericParameterClauseSyntax required;
            type_ TYPE 1 TypeSyntax required;
        }
        OptionalType OptionalTypeSyntax {
            wrapped_type WRAPPED_TYPE 0 TypeSyntax required;
            question_mark QUESTION_MARK 1 TokenSyntax required;
        }
        PackElementType PackElementTypeSyntax {
            each_keyword EACH_KEYWORD 0 TokenSyntax required;
            pack PACK 1 TypeSyntax required;
        }
        PackExpansionType PackExpansionTypeSyntax {
            repeat_keyword REPEAT_KEYWORD 0 TokenSyntax required;
            repetition_pattern REPETITION_PATTERN 1 TypeSyntax required;
        }
        SomeOrAnyType SomeOrAnyTypeSyntax {
            some_or_any_specifier SOME_OR_ANY_SPECIFIER 0 TokenSyntax required;
            constraint CONSTRAINT 1 TypeSyntax required;
        }
        SuppressedType SuppressedTypeSyntax {
            without_tilde WITHOUT_TILDE 0 TokenSyntax required;
            type_ TYPE 1 TypeSyntax required;
        }
        TupleType TupleTypeSyntax {
            left_paren LEFT_PAREN 0 TokenSyntax required;
            elements ELEMENTS 1 TupleTypeElementListSyntax required;
            right_paren RIGHT_PAREN 2 TokenSyntax required;
        }
    }
    pattern PatternSyntax {
        ExpressionPattern ExpressionPatternSyntax {
            expression EXPRESSION 0 ExprSyntax required;
        }
        IdentifierPattern IdentifierPatternSyntax {
            identifier IDENTIFIER 0 TokenSyntax required;
        }
        IsTypePattern IsTypePatternSyntax {
            is_keyword IS_KEYWORD 0 TokenSyntax required;
            type_ TYPE 1 TypeSyntax required;
        }
        MissingPattern MissingPatternSyntax {
            placeholder PLACEHOLDER 0 TokenSyntax required;
        }
        TuplePattern TuplePatternSyntax {
            left_paren LEFT_PAREN 0 TokenSyntax required;
            elements ELEMENTS 1 TuplePatternElementListSyntax required;
            right_paren RIGHT_PAREN 2 TokenSyntax required;
        }
        ValueBindingPattern ValueBindingPatternSyntax {
            binding_specifier BINDING_SPECIFIER 0 TokenSyntax required;
            pattern PATTERN 1 PatternSyntax required;
        }
        WildcardPattern WildcardPatternSyntax {
            wildcard WILDCARD 0 TokenSyntax required;
        }
    }
    other OtherSyntax {
        AbiAttributeArguments AbiAttributeArgumentsSyntax {
            provider PROVIDER 0 Syntax required;
        }
        AccessorBlock AccessorBlockSyntax {
            left_brace LEFT_BRACE 0 TokenSyntax required;
            accessors ACCESSORS 1 Syntax required;
            right_brace RIGHT_BRACE 2 TokenSyntax required;
        }
        AccessorEffectSpecifiers AccessorEffectSpecifiersSyntax {
            async_specifier ASYNC_SPECIFIER 0 TokenSyntax optional;
            throws_clause THROWS_CLAUSE 1 ThrowsClauseSyntax optional;
        }
        AccessorParameters AccessorParametersSyntax {
            left_paren LEFT_PAREN 0 TokenSyntax required;
            name NAME 1 TokenSyntax required;
            right_paren RIGHT_PAREN 2 TokenSyntax required;
        }
        ArrayElement ArrayElementSyntax {
            expression EXPRESSION 0 ExprSyntax required;
            trailing_comma TRAILING_COMMA 1 TokenSyntax optional;
        }
        Attribute AttributeSyntax {
            at_sign AT_SIGN 0 TokenSyntax required;
            attribute_name ATTRIBUTE_NAME 1 TypeSyntax required;
            left_paren LEFT_PAREN 2 TokenSyntax optional;
            arguments ARGUMENTS 3 Syntax optional;
            right_paren RIGHT_PAREN 4 TokenSyntax optional;
        }
        AvailabilityArgument AvailabilityArgumentSyntax {
            argument ARGUMENT 0 Syntax required;
            trailing_comma TRAILING_COMMA 1 TokenSyntax optional;
        }
        AvailabilityCondition AvailabilityConditionSyntax {
            availability_keyword AVAILABILITY_KEYWORD 0 TokenSyntax required;
            left_paren LEFT_PAREN 1 TokenSyntax required;
            availability_arguments AVAILABILITY_ARGUMENTS 2 AvailabilityArgumentListSyntax required;
            right_paren RIGHT_PAREN 3 TokenSyntax required;
        }
        AvailabilityLabeledArgument AvailabilityLabeledArgumentSyntax {
            label LABEL 0 TokenSyntax required;
            colon COLON 1 TokenSyntax required;
            value VALUE 2 Syntax required;
        }
        BackDeployedAttributeArguments BackDeployedAttributeArgumentsSyntax {
            before_label BEFORE_LABEL 0 TokenSyntax required;
            colon COLON 1 TokenSyntax required;
            platforms PLATFORMS 2 PlatformVersionItemListSyntax required;
        }
        CatchClause CatchClauseSyntax {
            catch_keyword CATCH_KEYWORD 0 TokenSyntax required;
            catch_items CATCH_ITEMS 1 CatchItemListSyntax required;
            body BODY 2 CodeBlockSyntax required;
        }
        CatchItem CatchItemSyntax {
            pattern PATTERN 0 PatternSyntax optional;
            where_clause WHERE_CLAUSE 1 WhereClauseSyntax optional;
            trailing_comma TRAILING_COMMA 2 TokenSyntax optional;
        }
        ClosureCapture ClosureCaptureSyntax {
            specifier SPECIFIER 0 ClosureCaptureSpecifierSyntax optional;
            name NAME 1 TokenSyntax required;
            initializer INITIALIZER 2 InitializerClauseSyntax optional;
            trailing_comma TRAILING_COMMA 3 TokenSyntax optional;
        }
        ClosureCaptureClause ClosureCaptureClauseSyntax {
            left_square LEFT_SQUARE 0 TokenSyntax required;
            items ITEMS 1 ClosureCaptureListSyntax required;
            right_square RIGHT_SQUARE 2 TokenSyntax required;
        }
        ClosureCaptureSpecifier ClosureCaptureSpecifierSyntax {
            specifier SPECIFIER 0 TokenSyntax required;
            left_paren LEFT_PAREN 1 TokenSyntax optional;
            detail DETAIL 2 TokenSyntax optional;
            right_paren RIGHT_PAREN 3 TokenSyntax optional;
        }
        ClosureParameter ClosureParameterSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            first_name FIRST_NAME 2 TokenSyntax required;
            second_name SECOND_NAME 3 TokenSyntax optional;
            colon COLON 4 TokenSyntax optional;
            type_ TYPE 5 TypeSyntax optional;
            ellipsis ELLIPSIS 6 TokenSyntax optional;
            trailing_comma TRAILING_COMMA 7 TokenSyntax optional;
        }
        ClosureParameterClause ClosureParameterClauseSyntax {
            left_paren LEFT_PAREN 0 TokenSyntax required;
            parameters PARAMETERS 1 ClosureParameterListSyntax required;
            right_paren RIGHT_PAREN 2 TokenSyntax required;
        }
        ClosureShorthandParameter ClosureShorthandParameterSyntax {
            name NAME 0 TokenSyntax required;
            trailing_comma TRAILING_COMMA 1 TokenSyntax optional;
        }
        ClosureSignature ClosureSignatureSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            capture CAPTURE 1 ClosureCaptureClauseSyntax optional;
            parameter_clause PARAMETER_CLAUSE 2 Syntax optional;
            effect_specifiers EFFECT_SPECIFIERS 3 TypeEffectSpecifiersSyntax optional;
            return_clause RETURN_CLAUSE 4 ReturnClauseSyntax optional;
            in_keyword IN_KEYWORD 5 TokenSyntax required;
        }
        CodeBlock CodeBlockSyntax {
            left_brace LEFT_BRACE 0 TokenSyntax required;
            statements STATEMENTS 1 CodeBlockItemListSyntax required;
            right_brace RIGHT_BRACE 2 TokenSyntax required;
        }
        CodeBlockItem CodeBlockItemSyntax {
            item ITEM 0 Syntax required;
            semicolon SEMICOLON 1 TokenSyntax optional;
        }
        CompositionTypeElement CompositionTypeElementSyntax {
            type_ TYPE 0 TypeSyntax required;
            ampersand AMPERSAND 1 TokenSyntax optional;
        }
        ConditionElement ConditionElementSyntax {
            condition CONDITION 0 Syntax required;
            trailing_comma TRAILING_COMMA 1 TokenSyntax optional;
        }
        ConformanceRequirement ConformanceRequirementSyntax {
            left_type LEFT_TYPE 0 TypeSyntax required;
            colon COLON 1 TokenSyntax required;
            right_type RIGHT_TYPE 2 TypeSyntax required;
        }
        DeclModifier DeclModifierSyntax {
            name NAME 0 TokenSyntax required;
            detail DETAIL 1 DeclModifierDetailSyntax optional;
        }
        DeclModifierDetail DeclModifierDetailSyntax {
            left_paren LEFT_PAREN 0 TokenSyntax required;
            detail DETAIL 1 TokenSyntax required;
            right_paren RIGHT_PAREN 2 TokenSyntax required;
        }
        DeclNameArgument DeclNameArgumentSyntax {
            name NAME 0 TokenSyntax required;
            colon COLON 1 TokenSyntax required;
        }
        DeclNameArguments DeclNameArgumentsSyntax {
            left_paren LEFT_PAREN 0 TokenSyntax required;
            arguments ARGUMENTS 1 DeclNameArgumentListSyntax required;
            right_paren RIGHT_PAREN 2 TokenSyntax required;
        }
        DeinitializerEffectSpecifiers DeinitializerEffectSpecifiersSyntax {
            async_specifier ASYNC_SPECIFIER 0 TokenSyntax optional;
        }
        DerivativeAttributeArguments DerivativeAttributeArgumentsSyntax {
            of_label OF_LABEL 0 TokenSyntax required;
            colon COLON 1 TokenSyntax required;
            original_decl_name ORIGINAL_DECL_NAME 2 ExprSyntax required;
            period PERIOD 3 TokenSyntax optional;
            accessor_specifier ACCESSOR_SPECIFIER 4 TokenSyntax optional;
            comma COMMA 5 TokenSyntax optional;
            arguments ARGUMENTS 6 DifferentiabilityWithRespectToArgumentSyntax optional;
        }
        DesignatedType DesignatedTypeSyntax {
            leading_comma LEADING_COMMA 0 TokenSyntax required;
            name NAME 1 TokenSyntax required;
        }
        DictionaryElement DictionaryElementSyntax {
            key KEY 0 ExprSyntax required;
            colon COLON 1 TokenSyntax required;
            value VALUE 2 ExprSyntax required;
            trailing_comma TRAILING_COMMA 3 TokenSyntax optional;
        }
        DifferentiabilityArgument DifferentiabilityArgumentSyntax {
            argument ARGUMENT 0 TokenSyntax required;
            trailing_comma TRAILING_COMMA 1 TokenSyntax optional;
        }
        DifferentiabilityArguments DifferentiabilityArgumentsSyntax {
            left_paren LEFT_PAREN 0 TokenSyntax required;
            arguments ARGUMENTS 1 DifferentiabilityArgumentListSyntax required;
            right_paren RIGHT_PAREN 2 TokenSyntax required;
        }
        DifferentiabilityWithRespectToArgument DifferentiabilityWithRespectToArgumentSyntax {
            wrt_label WRT_LABEL 0 TokenSyntax required;
            colon COLON 1 TokenSyntax required;
            arguments ARGUMENTS 2 Syntax required;
        }
        DifferentiableAttributeArguments DifferentiableAttributeArgumentsSyntax {
            kind_specifier KIND_SPECIFIER 0 TokenSyntax optional;
            kind_specifier_comma KIND_SPECIFIER_COMMA 1 TokenSyntax optional;
            arguments ARGUMENTS 2 DifferentiabilityWithRespectToArgumentSyntax optional;
            arguments_comma ARGUMENTS_COMMA 3 TokenSyntax optional;
            generic_where_clause GENERIC_WHERE_CLAUSE 4 GenericWhereClauseSyntax optional;
        }
        DocumentationAttributeArgument DocumentationAttributeArgumentSyntax {
            label LABEL 0 TokenSyntax required;
            colon COLON 1 TokenSyntax required;
            value VALUE 2 Syntax required;
            trailing_comma TRAILING_COMMA 3 TokenSyntax optional;
        }
        DynamicReplacementAttributeArguments DynamicReplacementAttributeArgumentsSyntax {
            for_label FOR_LABEL 0 TokenSyntax required;
            colon COLON 1 TokenSyntax required;
            decl_name DECL_NAME 2 DeclReferenceExprSyntax required;
        }
        EnumCaseElement EnumCaseElementSyntax {
            name NAME 0 TokenSyntax required;
            parameter_clause PARAMETER_CLAUSE 1 EnumCaseParameterClauseSyntax optional;
            raw_value RAW_VALUE 2 InitializerClauseSyntax optional;
            trailing_comma TRAILING_COMMA 3 TokenSyntax optional;
        }
        EnumCaseParameter EnumCaseParameterSyntax {
            modifiers MODIFIERS 0 DeclModifierListSyntax required;
            first_name FIRST_NAME 1 TokenSyntax optional;
            second_name SECOND_NAME 2 TokenSyntax optional;
            colon COLON 3 TokenSyntax optional;
            type_ TYPE 4 TypeSyntax required;
            default_value DEFAULT_VALUE 5 InitializerClauseSyntax optional;
            trailing_comma TRAILING_COMMA 6 TokenSyntax optional;
        }
        EnumCaseParameterClause EnumCaseParameterClauseSyntax {
            left_paren LEFT_PAREN 0 TokenSyntax required;
            parameters PARAMETERS 1 EnumCaseParameterListSyntax required;
            right_paren RIGHT_PAREN 2 TokenSyntax required;
        }
        ExpressionSegment ExpressionSegmentSyntax {
            backslash BACKSLASH 0 TokenSyntax required;
            pounds POUNDS 1 TokenSyntax optional;
            left_paren LEFT_PAREN 2 TokenSyntax required;
            expressions EXPRESSIONS 3 LabeledExprListSyntax required;
            right_paren RIGHT_PAREN 4 TokenSyntax required;
        }
        FunctionEffectSpecifiers FunctionEffectSpecifiersSyntax {
            async_specifier ASYNC_SPECIFIER 0 TokenSyntax optional;
            throws_clause THROWS_CLAUSE 1 ThrowsClauseSyntax optional;
        }
        FunctionParameter FunctionParameterSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            modifiers MODIFIERS 1 DeclModifierListSyntax required;
            first_name FIRST_NAME 2 TokenSyntax required;
            second_name SECOND_NAME 3 TokenSyntax optional;
            colon COLON 4 TokenSyntax required;
            type_ TYPE 5 TypeSyntax required;
            ellipsis ELLIPSIS 6 TokenSyntax optional;
            default_value DEFAULT_VALUE 7 InitializerClauseSyntax optional;
            trailing_comma TRAILING_COMMA 8 TokenSyntax optional;
        }
        FunctionParameterClause FunctionParameterClauseSyntax {
            left_paren LEFT_PAREN 0 TokenSyntax required;
            parameters PARAMETERS 1 FunctionParameterListSyntax required;
            right_paren RIGHT_PAREN 2 TokenSyntax required;
        }
        FunctionSignature FunctionSignatureSyntax {
            parameter_clause PARAMETER_CLAUSE 0 FunctionParameterClauseSyntax required;
            effect_specifiers EFFECT_SPECIFIERS 1 FunctionEffectSpecifiersSyntax optional;
            return_clause RETURN_CLAUSE 2 ReturnClauseSyntax optional;
        }
        GenericArgument GenericArgumentSyntax {
            argument ARGUMENT 0 Syntax required;
            trailing_comma TRAILING_COMMA 1 TokenSyntax optional;
        }
        GenericArgumentClause GenericArgumentClauseSyntax {
            left_angle LEFT_ANGLE 0 TokenSyntax required;
            arguments ARGUMENTS 1 GenericArgumentListSyntax required;
            right_angle RIGHT_ANGLE 2 TokenSyntax required;
        }
        GenericParameter GenericParameterSyntax {
            attributes ATTRIBUTES 0 AttributeListSyntax required;
            specifier SPECIFIER 1 TokenSyntax optional;
            name NAME 2 TokenSyntax required;
            colon COLON 3 TokenSyntax optional;
            inherited_type INHERITED_TYPE 4 TypeSyntax optional;
            trailing_comma TRAILING_COMMA 5 TokenSyntax optional;
        }
        GenericParameterClause GenericParameterClauseSyntax {
            left_angle LEFT_ANGLE 0 TokenSyntax required;
            parameters PARAMETERS 1 GenericParameterListSyntax required;
            generic_where_clause GENERIC_WHERE_CLAUSE 2 GenericWhereClauseSyntax optional;
            right_angle RIGHT_ANGLE 3 TokenSyntax required;
        }
        GenericRequirement GenericRequirementSyntax {
            requirement REQUIREMENT 0 Syntax required;
            trailing_comma TRAILING_COMMA 1 TokenSyntax optional;
        }
        GenericWhereClause GenericWhereClauseSyntax {
            where_keyword WHERE_KEYWORD 0 TokenSyntax required;
            requirements REQUIREMENTS 1 GenericRequirementListSyntax required;
        }
        IfConfigClause IfConfigClauseSyntax {
            pound_keyword POUND_KEYWORD 0 TokenSyntax required;
            condition CONDITION 1 ExprSyntax optional;
            elements ELEMENTS 2 Syntax optional;
        }
        ImplementsAttributeArguments ImplementsAttributeArgumentsSyntax {
            type_ TYPE 0 TypeSyntax required;
            comma COMMA 1 TokenSyntax required;
            decl_name DECL_NAME 2 DeclReferenceExprSyntax required;
        }
        ImportPathComponent ImportPathComponentSyntax {
            name NAME 0 TokenSyntax required;
            trailing_period TRAILING_PERIOD 1 TokenSyntax optional;
        }
        InheritanceClause InheritanceClauseSyntax {
            colon COLON 0 TokenSyntax required;
            inherited_types INHERITED_TYPES 1 InheritedTypeListSyntax required;
        }
        InheritedType InheritedTypeSyntax {
            type_ TYPE 0 TypeSyntax required;
            trailing_comma TRAILING_COMMA 1 TokenSyntax optional;
        }
        InitializerClause InitializerClauseSyntax {
            equal EQUAL 0 TokenSyntax required;
            value VALUE 1 ExprSyntax required;
        }
        KeyPathComponent KeyPathComponentSyntax {
            period PERIOD 0 TokenSyntax optional;
            component COMPONENT 1 Syntax required;
        }
        KeyPathMethodComponent KeyPathMethodComponentSyntax {
            decl_name DECL_NAME 0 DeclReferenceExprSyntax required;
            left_paren LEFT_PAREN 1 TokenSyntax required;
            arguments ARGUMENTS 2 LabeledExprListSyntax required;
            right_paren RIGHT_PAREN 3 TokenSyntax required;
        }
        KeyPathOptionalComponent KeyPathOptionalComponentSyntax {
            question_or_exclamation_mark QUESTION_OR_EXCLAMATION_MARK 0 TokenSyntax required;
        }
        KeyPathPropertyComponent KeyPathPropertyComponentSyntax {
            decl_name DECL_NAME 0 DeclReferenceExprSyntax required;
            generic_argument_clause GENERIC_ARGUMENT_CLAUSE 1 GenericArgumentClauseSyntax optional;
        }
        KeyPathSubscriptComponent KeyPathSubscriptComponentSyntax {
            left_square LEFT_SQUARE 0 TokenSyntax required;
            arguments ARGUMENTS 1 LabeledExprListSyntax required;
            right_square RIGHT_SQUARE 2 TokenSyntax required;
        }
        LabeledExpr LabeledExprSyntax {
            label LABEL 0 TokenSyntax optional;
            colon COLON 1 TokenSyntax optional;
            expression EXPRESSION 2 ExprSyntax required;
            trailing_comma TRAILING_COMMA 3 TokenSyntax optional;
        }
        LabeledSpecializeArgument LabeledSpecializeArgumentSyntax {
            label LABEL 0 TokenSyntax required;
            colon COLON 1 TokenSyntax required;
            value VALUE 2 TokenSyntax required;
            trailing_comma TRAILING_COMMA 3 TokenSyntax optional;
        }
        LayoutRequirement LayoutRequirementSyntax {
            type_ TYPE 0 TypeSyntax required;
            colon COLON 1 TokenSyntax required;
            layout_specifier LAYOUT_SPECIFIER 2 TokenSyntax required;
            left_paren LEFT_PAREN 3 TokenSyntax optional;
            size SIZE 4 TokenSyntax optional;
            comma COMMA 5 TokenSyntax optional;
            alignment ALIGNMENT 6 TokenSyntax optional;
            right_paren RIGHT_PAREN 7 TokenSyntax optional;
        }
        LifetimeSpecifierArgument LifetimeSpecifierArgumentSyntax {
            parameter PARAMETER 0 TokenSyntax required;
            trailing_comma TRAILING_COMMA 1 TokenSyntax optional;
        }
        LifetimeTypeSpecifier LifetimeTypeSpecifierSyntax {
            depends_on_keyword DEPENDS_ON_KEYWORD 0 TokenSyntax required;
            left_paren LEFT_PAREN 1 TokenSyntax required;
            scoped_keyword SCOPED_KEYWORD 2 TokenSyntax optional;
            arguments ARGUMENTS 3 LifetimeSpecifierArgumentListSyntax required;
            right_paren RIGHT_PAREN 4 TokenSyntax required;
        }
        MatchingPatternCondition MatchingPatternConditionSyntax {
            case_keyword CASE_KEYWORD 0 TokenSyntax required;
            pattern PATTERN 1 PatternSyntax required;
            type_annotation TYPE_ANNOTATION 2 TypeAnnotationSyntax optional;
            initializer INITIALIZER 3 InitializerClauseSyntax required;
        }
        MemberBlock MemberBlockSyntax {
            left_brace LEFT_BRACE 0 TokenSyntax required;
            members MEMBERS 1 MemberBlockItemListSyntax required;
            right_brace RIGHT_BRACE 2 TokenSyntax required;
        }
        MemberBlockItem MemberBlockItemSyntax {
            decl DECL 0 DeclSyntax required;
            semicolon SEMICOLON 1 TokenSyntax optional;
        }
        Missing MissingSyntax {
            placeholder PLACEHOLDER 0 TokenSyntax required;
        }
        ModuleSelector ModuleSelectorSyntax {
            module_name MODULE_NAME 0 TokenSyntax required;
            colon_colon COLON_COLON 1 TokenSyntax required;
        }
        MultipleTrailingClosureElement MultipleTrailingClosureElementSyntax {
            label LABEL 0 TokenSyntax required;
            colon COLON 1 TokenSyntax required;
            closure CLOSURE 2 ClosureExprSyntax required;
        }
        NonisolatedSpecifierArgument NonisolatedSpecifierArgumentSyntax {
            left_paren LEFT_PAREN 0 TokenSyntax required;
            nonsending_keyword NONSENDING_KEYWORD 1 TokenSyntax required;
            right_paren RIGHT_PAREN 2 TokenSyntax required;
        }
        NonisolatedTypeSpecifier NonisolatedTypeSpecifierSyntax {
            nonisolated_keyword NONISOLATED_KEYWORD 0 TokenSyntax required;
            argument ARGUMENT 1 NonisolatedSpecifierArgumentSyntax optional;
        }
        ObjCSelectorPiece ObjCSelectorPieceSyntax {
            name NAME 0 TokenSyntax optional;
            colon COLON 1 TokenSyntax optional;
        }
        OperatorPrecedenceAndTypes OperatorPrecedenceAndTypesSyntax {
            colon COLON 0 TokenSyntax required;
            precedence_group PRECEDENCE_GROUP 1 TokenSyntax required;
            designated_types DESIGNATED_TYPES 2 DesignatedTypeListSyntax required;
        }
        OptionalBindingCondition OptionalBindingConditionSyntax {
            binding_specifier BINDING_SPECIFIER 0 TokenSyntax required;
            pattern PATTERN 1 PatternSyntax required;
            type_annotation TYPE_ANNOTATION 2 TypeAnnotationSyntax optional;
            initializer INITIALIZER 3 InitializerClauseSyntax optional;
        }
        OriginallyDefinedInAttributeArguments OriginallyDefinedInAttributeArgumentsSyntax {
            module_label MODULE_LABEL 0 TokenSyntax required;
            colon COLON 1 TokenSyntax required;
            module_name MODULE_NAME 2 StringLiteralExprSyntax required;
            comma COMMA 3 TokenSyntax required;
            platforms PLATFORMS 4 PlatformVersionItemListSyntax required;
        }
        PatternBinding PatternBindingSyntax {
            pattern PATTERN 0 PatternSyntax required;
            type_annotation TYPE_ANNOTATION 1 TypeAnnotationSyntax optional;
            initializer INITIALIZER 2 InitializerClauseSyntax optional;
            accessor_block ACCESSOR_BLOCK 3 AccessorBlockSyntax optional;
            trailing_comma TRAILING_COMMA 4 TokenSyntax optional;
        }
        PlatformVersion PlatformVersionSyntax {
            platform PLATFORM 0 TokenSyntax required;
            version VERSION 1 VersionTupleSyntax optional;
        }
        PlatformVersionItem PlatformVersionItemSyntax {
            platform_version PLATFORM_VERSION 0 PlatformVersionSyntax required;
            trailing_comma TRAILING_COMMA 1 TokenSyntax optional;
        }
        PoundSourceLocationArguments PoundSourceLocationArgumentsSyntax {
            file_label FILE_LABEL 0 TokenSyntax required;
            file_colon FILE_COLON 1 TokenSyntax required;
            file_name FILE_NAME 2 SimpleStringLiteralExprSyntax required;
            comma COMMA 3 TokenSyntax required;
            line_label LINE_LABEL 4 TokenSyntax required;
            line_colon LINE_COLON 5 TokenSyntax required;
            line_number LINE_NUMBER 6 TokenSyntax required;
        }
        PrecedenceGroupAssignment PrecedenceGroupAssignmentSyntax {
            assignment_label ASSIGNMENT_LABEL 0 TokenSyntax required;
            colon COLON 1 TokenSyntax required;
            value VALUE 2 TokenSyntax required;
        }
        PrecedenceGroupAssociativity PrecedenceGroupAssociativitySyntax {
            associativity_label ASSOCIATIVITY_LABEL 0 TokenSyntax required;
            colon COLON 1 TokenSyntax required;
            value VALUE 2 TokenSyntax required;
        }
        PrecedenceGroupName PrecedenceGroupNameSyntax {
            name NAME 0 TokenSyntax required;
            trailing_comma TRAILING_COMMA 1 TokenSyntax optional;
        }
        PrecedenceGroupRelation PrecedenceGroupRelationSyntax {
            higher_than_or_lower_than_label HIGHER_THAN_OR_LOWER_THAN_LABEL 0 TokenSyntax required;
            colon COLON 1 TokenSyntax required;
            precedence_groups PRECEDENCE_GROUPS 2 PrecedenceGroupNameListSyntax required;
        }
        PrimaryAssociatedType PrimaryAssociatedTypeSyntax {
            name NAME 0 TokenSyntax required;
            trailing_comma TRAILING_COMMA 1 TokenSyntax optional;
        }
        PrimaryAssociatedTypeClause PrimaryAssociatedTypeClauseSyntax {
            left_angle LEFT_ANGLE 0 TokenSyntax required;
            primary_associated_types PRIMARY_ASSOCIATED_TYPES 1 PrimaryAssociatedTypeListSyntax required;
            right_angle RIGHT_ANGLE 2 TokenSyntax required;
        }
        ReturnClause ReturnClauseSyntax {
            arrow ARROW 0 TokenSyntax required;
            type_ TYPE 1 TypeSyntax required;
        }
        SameTypeRequirement SameTypeRequirementSyntax {
            left_type LEFT_TYPE 0 Syntax required;
            equal EQUAL 1 TokenSyntax required;
            right_type RIGHT_TYPE 2 Syntax required;
        }
        SimpleTypeSpecifier SimpleTypeSpecifierSyntax {
            specifier SPECIFIER 0 TokenSyntax required;
        }
        SourceFile SourceFileSyntax {
            shebang SHEBANG 0 TokenSyntax optional;
            statements STATEMENTS 1 CodeBlockItemListSyntax required;
            end_of_file_token END_OF_FILE_TOKEN 2 TokenSyntax required;
        }
        SpecializeAvailabilityArgument SpecializeAvailabilityArgumentSyntax {
            availability_label AVAILABILITY_LABEL 0 TokenSyntax required;
            colon COLON 1 TokenSyntax required;
            availability_arguments AVAILABILITY_ARGUMENTS 2 AvailabilityArgumentListSyntax required;
            semicolon SEMICOLON 3 TokenSyntax required;
        }
        SpecializedAttributeArgument SpecializedAttributeArgumentSyntax {
            generic_where_clause GENERIC_WHERE_CLAUSE 0 GenericWhereClauseSyntax required;
        }
        SpecializeTargetFunctionArgument SpecializeTargetFunctionArgumentSyntax {
            target_label TARGET_LABEL 0 TokenSyntax required;
            colon COLON 1 TokenSyntax required;
            decl_name DECL_NAME 2 DeclReferenceExprSyntax required;
            trailing_comma TRAILING_COMMA 3 TokenSyntax optional;
        }
        StringSegment StringSegmentSyntax {
            content CONTENT 0 TokenSyntax required;
        }
        SwitchCase SwitchCaseSyntax {
            attribute ATTRIBUTE 0 AttributeSyntax optional;
            label LABEL 1 Syntax required;
            statements STATEMENTS 2 CodeBlockItemListSyntax required;
        }
        SwitchCaseItem SwitchCaseItemSyntax {
            pattern PATTERN 0 PatternSyntax required;
            where_clause WHERE_CLAUSE 1 WhereClauseSyntax optional;
            trailing_comma TRAILING_COMMA 2 TokenSyntax optional;
        }
        SwitchCaseLabel SwitchCaseLabelSyntax {
            case_keyword CASE_KEYWORD 0 TokenSyntax required;
            case_items CASE_ITEMS 1 SwitchCaseItemListSyntax required;
            colon COLON 2 TokenSyntax required;
        }
        SwitchDefaultLabel SwitchDefaultLabelSyntax {
            default_keyword DEFAULT_KEYWORD 0 TokenSyntax required;
            colon COLON 1 TokenSyntax required;
        }
        ThrowsClause ThrowsClauseSyntax {
            throws_specifier THROWS_SPECIFIER 0 TokenSyntax required;
            left_paren LEFT_PAREN 1 TokenSyntax optional;
            type_ TYPE 2 TypeSyntax optional;
            right_paren RIGHT_PAREN 3 TokenSyntax optional;
        }
        TuplePatternElement TuplePatternElementSyntax {
            label LABEL 0 TokenSyntax optional;
            colon COLON 1 TokenSyntax optional;
            pattern PATTERN 2 PatternSyntax required;
            trailing_comma TRAILING_COMMA 3 TokenSyntax optional;
        }
        TupleTypeElement TupleTypeElementSyntax {
            inout_keyword INOUT_KEYWORD 0 TokenSyntax optional;
            first_name FIRST_NAME 1 TokenSyntax optional;
            second_name SECOND_NAME 2 TokenSyntax optional;
            colon COLON 3 TokenSyntax optional;
            type_ TYPE 4 TypeSyntax required;
            ellipsis ELLIPSIS 5 TokenSyntax optional;
            trailing_comma TRAILING_COMMA 6 TokenSyntax optional;
        }
        TypeAnnotation TypeAnnotationSyntax {
            colon COLON 0 TokenSyntax required;
            type_ TYPE 1 TypeSyntax required;
        }
        TypeEffectSpecifiers TypeEffectSpecifiersSyntax {
            async_specifier ASYNC_SPECIFIER 0 TokenSyntax optional;
            throws_clause THROWS_CLAUSE 1 ThrowsClauseSyntax optional;
        }
        TypeInitializerClause TypeInitializerClauseSyntax {
            equal EQUAL 0 TokenSyntax required;
            value VALUE 1 TypeSyntax required;
        }
        VersionComponent VersionComponentSyntax {
            period PERIOD 0 TokenSyntax required;
            number NUMBER 1 TokenSyntax required;
        }
        VersionTuple VersionTupleSyntax {
            major MAJOR 0 TokenSyntax required;
            components COMPONENTS 1 VersionComponentListSyntax required;
        }
        WhereClause WhereClauseSyntax {
            where_keyword WHERE_KEYWORD 0 TokenSyntax required;
            condition CONDITION 1 ExprSyntax required;
        }
        YieldedExpression YieldedExpressionSyntax {
            expression EXPRESSION 0 ExprSyntax required;
            comma COMMA 1 TokenSyntax optional;
        }
        YieldedExpressionsClause YieldedExpressionsClauseSyntax {
            left_paren LEFT_PAREN 0 TokenSyntax required;
            elements ELEMENTS 1 YieldedExpressionListSyntax required;
            right_paren RIGHT_PAREN 2 TokenSyntax required;
        }
    }
    ; collection {
        AccessorDeclList AccessorDeclListSyntax AccessorDeclSyntax;
        ArrayElementList ArrayElementListSyntax ArrayElementSyntax;
        AttributeList AttributeListSyntax Syntax;
        AvailabilityArgumentList AvailabilityArgumentListSyntax AvailabilityArgumentSyntax;
        CatchClauseList CatchClauseListSyntax CatchClauseSyntax;
        CatchItemList CatchItemListSyntax CatchItemSyntax;
        ClosureCaptureList ClosureCaptureListSyntax ClosureCaptureSyntax;
        ClosureParameterList ClosureParameterListSyntax ClosureParameterSyntax;
        ClosureShorthandParameterList ClosureShorthandParameterListSyntax ClosureShorthandParameterSyntax;
        CodeBlockItemList CodeBlockItemListSyntax CodeBlockItemSyntax;
        CompositionTypeElementList CompositionTypeElementListSyntax CompositionTypeElementSyntax;
        ConditionElementList ConditionElementListSyntax ConditionElementSyntax;
        DeclModifierList DeclModifierListSyntax DeclModifierSyntax;
        DeclNameArgumentList DeclNameArgumentListSyntax DeclNameArgumentSyntax;
        DesignatedTypeList DesignatedTypeListSyntax DesignatedTypeSyntax;
        DictionaryElementList DictionaryElementListSyntax DictionaryElementSyntax;
        DifferentiabilityArgumentList DifferentiabilityArgumentListSyntax DifferentiabilityArgumentSyntax;
        DocumentationAttributeArgumentList DocumentationAttributeArgumentListSyntax DocumentationAttributeArgumentSyntax;
        EffectsAttributeArgumentList EffectsAttributeArgumentListSyntax TokenSyntax;
        EnumCaseElementList EnumCaseElementListSyntax EnumCaseElementSyntax;
        EnumCaseParameterList EnumCaseParameterListSyntax EnumCaseParameterSyntax;
        ExprList ExprListSyntax ExprSyntax;
        FunctionParameterList FunctionParameterListSyntax FunctionParameterSyntax;
        GenericArgumentList GenericArgumentListSyntax GenericArgumentSyntax;
        GenericParameterList GenericParameterListSyntax GenericParameterSyntax;
        GenericRequirementList GenericRequirementListSyntax GenericRequirementSyntax;
        IfConfigClauseList IfConfigClauseListSyntax IfConfigClauseSyntax;
        ImportPathComponentList ImportPathComponentListSyntax ImportPathComponentSyntax;
        InheritedTypeList InheritedTypeListSyntax InheritedTypeSyntax;
        KeyPathComponentList KeyPathComponentListSyntax KeyPathComponentSyntax;
        LabeledExprList LabeledExprListSyntax LabeledExprSyntax;
        LifetimeSpecifierArgumentList LifetimeSpecifierArgumentListSyntax LifetimeSpecifierArgumentSyntax;
        MemberBlockItemList MemberBlockItemListSyntax MemberBlockItemSyntax;
        MultipleTrailingClosureElementList MultipleTrailingClosureElementListSyntax MultipleTrailingClosureElementSyntax;
        ObjCSelectorPieceList ObjCSelectorPieceListSyntax ObjCSelectorPieceSyntax;
        PatternBindingList PatternBindingListSyntax PatternBindingSyntax;
        PlatformVersionItemList PlatformVersionItemListSyntax PlatformVersionItemSyntax;
        PrecedenceGroupAttributeList PrecedenceGroupAttributeListSyntax Syntax;
        PrecedenceGroupNameList PrecedenceGroupNameListSyntax PrecedenceGroupNameSyntax;
        PrimaryAssociatedTypeList PrimaryAssociatedTypeListSyntax PrimaryAssociatedTypeSyntax;
        SimpleStringLiteralSegmentList SimpleStringLiteralSegmentListSyntax StringSegmentSyntax;
        SpecializeAttributeArgumentList SpecializeAttributeArgumentListSyntax Syntax;
        StringLiteralSegmentList StringLiteralSegmentListSyntax Syntax;
        SwitchCaseItemList SwitchCaseItemListSyntax SwitchCaseItemSyntax;
        SwitchCaseList SwitchCaseListSyntax Syntax;
        TuplePatternElementList TuplePatternElementListSyntax TuplePatternElementSyntax;
        TupleTypeElementList TupleTypeElementListSyntax TupleTypeElementSyntax;
        TypeSpecifierList TypeSpecifierListSyntax Syntax;
        UnexpectedNodes UnexpectedNodesSyntax Syntax;
        VersionComponentList VersionComponentListSyntax VersionComponentSyntax;
        YieldedExpressionList YieldedExpressionListSyntax YieldedExpressionSyntax;
    }
}
