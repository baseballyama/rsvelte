use oxc_ast::AstType;

use super::FIRST_TYPESCRIPT_KIND;

/// Whether TypeScript alone has nodes of kind `ty`: a new kind fails to compile here until it is
/// sorted.
#[expect(clippy::too_many_lines, reason = "one arm per kind")]
const fn is_typescript(ty: AstType) -> bool {
    match ty {
        AstType::Program
        | AstType::IdentifierName
        | AstType::IdentifierReference
        | AstType::BindingIdentifier
        | AstType::LabelIdentifier
        | AstType::ThisExpression
        | AstType::ArrayExpression
        | AstType::Elision
        | AstType::ObjectExpression
        | AstType::ObjectProperty
        | AstType::ObjectMethodProperty
        | AstType::TemplateLiteral
        | AstType::TaggedTemplateExpression
        | AstType::TemplateElement
        | AstType::ComputedMemberExpression
        | AstType::StaticMemberExpression
        | AstType::PrivateFieldExpression
        | AstType::CallExpression
        | AstType::NewExpression
        | AstType::ImportMeta
        | AstType::NewTarget
        | AstType::SpreadElement
        | AstType::UpdateExpression
        | AstType::UnaryExpression
        | AstType::BinaryExpression
        | AstType::PrivateInExpression
        | AstType::LogicalExpression
        | AstType::ConditionalExpression
        | AstType::AssignmentExpression
        | AstType::ArrayAssignmentTarget
        | AstType::ObjectAssignmentTarget
        | AstType::AssignmentTargetRest
        | AstType::AssignmentTargetWithDefault
        | AstType::AssignmentTargetPropertyIdentifier
        | AstType::AssignmentTargetPropertyProperty
        | AstType::SequenceExpression
        | AstType::Super
        | AstType::AwaitExpression
        | AstType::ChainExpression
        | AstType::ParenthesizedExpression
        | AstType::Directive
        | AstType::Hashbang
        | AstType::BlockStatement
        | AstType::VariableDeclaration
        | AstType::VariableDeclarator
        | AstType::EmptyStatement
        | AstType::ExpressionStatement
        | AstType::IfStatement
        | AstType::DoWhileStatement
        | AstType::WhileStatement
        | AstType::ForStatement
        | AstType::ForInStatement
        | AstType::ForOfStatement
        | AstType::ContinueStatement
        | AstType::BreakStatement
        | AstType::ReturnStatement
        | AstType::WithStatement
        | AstType::SwitchStatement
        | AstType::SwitchCase
        | AstType::LabeledStatement
        | AstType::ThrowStatement
        | AstType::TryStatement
        | AstType::CatchClause
        | AstType::CatchParameter
        | AstType::DebuggerStatement
        | AstType::AssignmentPattern
        | AstType::ObjectPattern
        | AstType::BindingProperty
        | AstType::ArrayPattern
        | AstType::BindingRestElement
        | AstType::Function
        | AstType::FormalParameters
        | AstType::FormalParameter
        | AstType::FormalParameterRest
        | AstType::FunctionBody
        | AstType::ArrowFunctionExpression
        | AstType::YieldExpression
        | AstType::Class
        | AstType::ClassBody
        | AstType::MethodDefinition
        | AstType::PropertyDefinition
        | AstType::PrivateIdentifier
        | AstType::StaticBlock
        | AstType::AccessorProperty
        | AstType::ImportExpression
        | AstType::ImportDeclaration
        | AstType::ImportSpecifier
        | AstType::ImportDefaultSpecifier
        | AstType::ImportNamespaceSpecifier
        | AstType::WithClause
        | AstType::ImportAttribute
        | AstType::ExportDeclaration
        | AstType::ExportNamedDeclaration
        | AstType::ExportFromDeclaration
        | AstType::ExportDefaultDeclaration
        | AstType::ExportAllDeclaration
        | AstType::ExportSpecifier
        | AstType::V8IntrinsicExpression
        | AstType::BooleanLiteral
        | AstType::NullLiteral
        | AstType::NumericLiteral
        | AstType::StringLiteral
        | AstType::BigIntLiteral
        | AstType::RegExpLiteral
        | AstType::JSXElement
        | AstType::JSXOpeningElement
        | AstType::JSXClosingElement
        | AstType::JSXFragment
        | AstType::JSXOpeningFragment
        | AstType::JSXClosingFragment
        | AstType::JSXNamespacedName
        | AstType::JSXMemberExpression
        | AstType::JSXExpressionContainer
        | AstType::JSXEmptyExpression
        | AstType::JSXAttribute
        | AstType::JSXSpreadAttribute
        | AstType::JSXIdentifier
        | AstType::JSXSpreadChild
        | AstType::JSXText => false,
        AstType::TSThisParameter
        | AstType::TSEnumDeclaration
        | AstType::TSEnumBody
        | AstType::TSEnumMember
        | AstType::TSTypeAnnotation
        | AstType::TSLiteralType
        | AstType::TSConditionalType
        | AstType::TSUnionType
        | AstType::TSIntersectionType
        | AstType::TSParenthesizedType
        | AstType::TSTypeOperator
        | AstType::TSArrayType
        | AstType::TSIndexedAccessType
        | AstType::TSTupleType
        | AstType::TSNamedTupleMember
        | AstType::TSOptionalType
        | AstType::TSRestType
        | AstType::TSAnyKeyword
        | AstType::TSStringKeyword
        | AstType::TSBooleanKeyword
        | AstType::TSNumberKeyword
        | AstType::TSNeverKeyword
        | AstType::TSIntrinsicKeyword
        | AstType::TSUnknownKeyword
        | AstType::TSNullKeyword
        | AstType::TSUndefinedKeyword
        | AstType::TSVoidKeyword
        | AstType::TSSymbolKeyword
        | AstType::TSThisType
        | AstType::TSObjectKeyword
        | AstType::TSBigIntKeyword
        | AstType::TSTypeReference
        | AstType::TSQualifiedName
        | AstType::TSTypeParameterInstantiation
        | AstType::TSTypeParameter
        | AstType::TSTypeParameterDeclaration
        | AstType::TSTypeAliasDeclaration
        | AstType::TSClassImplements
        | AstType::TSInterfaceDeclaration
        | AstType::TSInterfaceBody
        | AstType::TSPropertySignature
        | AstType::TSIndexSignature
        | AstType::TSCallSignatureDeclaration
        | AstType::TSMethodSignature
        | AstType::TSConstructSignatureDeclaration
        | AstType::TSIndexSignatureName
        | AstType::TSInterfaceHeritage
        | AstType::TSTypePredicate
        | AstType::TSExternalModuleDeclaration
        | AstType::TSNamespaceDeclaration
        | AstType::TSGlobalDeclaration
        | AstType::TSModuleBlock
        | AstType::TSTypeLiteral
        | AstType::TSInferType
        | AstType::TSTypeQuery
        | AstType::TSImportType
        | AstType::TSImportTypeQualifiedName
        | AstType::TSFunctionType
        | AstType::TSConstructorType
        | AstType::TSMappedType
        | AstType::TSTemplateLiteralType
        | AstType::TSAsExpression
        | AstType::TSSatisfiesExpression
        | AstType::TSTypeAssertion
        | AstType::TSImportEqualsDeclaration
        | AstType::TSExternalModuleReference
        | AstType::TSNonNullExpression
        | AstType::Decorator
        | AstType::TSExportAssignment
        | AstType::TSNamespaceExportDeclaration
        | AstType::TSInstantiationExpression
        | AstType::JSDocNullableType
        | AstType::JSDocNonNullableType
        | AstType::JSDocUnknownType => true,
    }
}

/// Every kind, in oxc's order.
const EVERY_KIND: [AstType; 193] = [
    AstType::Program,
    AstType::IdentifierName,
    AstType::IdentifierReference,
    AstType::BindingIdentifier,
    AstType::LabelIdentifier,
    AstType::ThisExpression,
    AstType::ArrayExpression,
    AstType::Elision,
    AstType::ObjectExpression,
    AstType::ObjectProperty,
    AstType::ObjectMethodProperty,
    AstType::TemplateLiteral,
    AstType::TaggedTemplateExpression,
    AstType::TemplateElement,
    AstType::ComputedMemberExpression,
    AstType::StaticMemberExpression,
    AstType::PrivateFieldExpression,
    AstType::CallExpression,
    AstType::NewExpression,
    AstType::ImportMeta,
    AstType::NewTarget,
    AstType::SpreadElement,
    AstType::UpdateExpression,
    AstType::UnaryExpression,
    AstType::BinaryExpression,
    AstType::PrivateInExpression,
    AstType::LogicalExpression,
    AstType::ConditionalExpression,
    AstType::AssignmentExpression,
    AstType::ArrayAssignmentTarget,
    AstType::ObjectAssignmentTarget,
    AstType::AssignmentTargetRest,
    AstType::AssignmentTargetWithDefault,
    AstType::AssignmentTargetPropertyIdentifier,
    AstType::AssignmentTargetPropertyProperty,
    AstType::SequenceExpression,
    AstType::Super,
    AstType::AwaitExpression,
    AstType::ChainExpression,
    AstType::ParenthesizedExpression,
    AstType::Directive,
    AstType::Hashbang,
    AstType::BlockStatement,
    AstType::VariableDeclaration,
    AstType::VariableDeclarator,
    AstType::EmptyStatement,
    AstType::ExpressionStatement,
    AstType::IfStatement,
    AstType::DoWhileStatement,
    AstType::WhileStatement,
    AstType::ForStatement,
    AstType::ForInStatement,
    AstType::ForOfStatement,
    AstType::ContinueStatement,
    AstType::BreakStatement,
    AstType::ReturnStatement,
    AstType::WithStatement,
    AstType::SwitchStatement,
    AstType::SwitchCase,
    AstType::LabeledStatement,
    AstType::ThrowStatement,
    AstType::TryStatement,
    AstType::CatchClause,
    AstType::CatchParameter,
    AstType::DebuggerStatement,
    AstType::AssignmentPattern,
    AstType::ObjectPattern,
    AstType::BindingProperty,
    AstType::ArrayPattern,
    AstType::BindingRestElement,
    AstType::Function,
    AstType::FormalParameters,
    AstType::FormalParameter,
    AstType::FormalParameterRest,
    AstType::FunctionBody,
    AstType::ArrowFunctionExpression,
    AstType::YieldExpression,
    AstType::Class,
    AstType::ClassBody,
    AstType::MethodDefinition,
    AstType::PropertyDefinition,
    AstType::PrivateIdentifier,
    AstType::StaticBlock,
    AstType::AccessorProperty,
    AstType::ImportExpression,
    AstType::ImportDeclaration,
    AstType::ImportSpecifier,
    AstType::ImportDefaultSpecifier,
    AstType::ImportNamespaceSpecifier,
    AstType::WithClause,
    AstType::ImportAttribute,
    AstType::ExportDeclaration,
    AstType::ExportNamedDeclaration,
    AstType::ExportFromDeclaration,
    AstType::ExportDefaultDeclaration,
    AstType::ExportAllDeclaration,
    AstType::ExportSpecifier,
    AstType::V8IntrinsicExpression,
    AstType::BooleanLiteral,
    AstType::NullLiteral,
    AstType::NumericLiteral,
    AstType::StringLiteral,
    AstType::BigIntLiteral,
    AstType::RegExpLiteral,
    AstType::JSXElement,
    AstType::JSXOpeningElement,
    AstType::JSXClosingElement,
    AstType::JSXFragment,
    AstType::JSXOpeningFragment,
    AstType::JSXClosingFragment,
    AstType::JSXNamespacedName,
    AstType::JSXMemberExpression,
    AstType::JSXExpressionContainer,
    AstType::JSXEmptyExpression,
    AstType::JSXAttribute,
    AstType::JSXSpreadAttribute,
    AstType::JSXIdentifier,
    AstType::JSXSpreadChild,
    AstType::JSXText,
    AstType::TSThisParameter,
    AstType::TSEnumDeclaration,
    AstType::TSEnumBody,
    AstType::TSEnumMember,
    AstType::TSTypeAnnotation,
    AstType::TSLiteralType,
    AstType::TSConditionalType,
    AstType::TSUnionType,
    AstType::TSIntersectionType,
    AstType::TSParenthesizedType,
    AstType::TSTypeOperator,
    AstType::TSArrayType,
    AstType::TSIndexedAccessType,
    AstType::TSTupleType,
    AstType::TSNamedTupleMember,
    AstType::TSOptionalType,
    AstType::TSRestType,
    AstType::TSAnyKeyword,
    AstType::TSStringKeyword,
    AstType::TSBooleanKeyword,
    AstType::TSNumberKeyword,
    AstType::TSNeverKeyword,
    AstType::TSIntrinsicKeyword,
    AstType::TSUnknownKeyword,
    AstType::TSNullKeyword,
    AstType::TSUndefinedKeyword,
    AstType::TSVoidKeyword,
    AstType::TSSymbolKeyword,
    AstType::TSThisType,
    AstType::TSObjectKeyword,
    AstType::TSBigIntKeyword,
    AstType::TSTypeReference,
    AstType::TSQualifiedName,
    AstType::TSTypeParameterInstantiation,
    AstType::TSTypeParameter,
    AstType::TSTypeParameterDeclaration,
    AstType::TSTypeAliasDeclaration,
    AstType::TSClassImplements,
    AstType::TSInterfaceDeclaration,
    AstType::TSInterfaceBody,
    AstType::TSPropertySignature,
    AstType::TSIndexSignature,
    AstType::TSCallSignatureDeclaration,
    AstType::TSMethodSignature,
    AstType::TSConstructSignatureDeclaration,
    AstType::TSIndexSignatureName,
    AstType::TSInterfaceHeritage,
    AstType::TSTypePredicate,
    AstType::TSExternalModuleDeclaration,
    AstType::TSNamespaceDeclaration,
    AstType::TSGlobalDeclaration,
    AstType::TSModuleBlock,
    AstType::TSTypeLiteral,
    AstType::TSInferType,
    AstType::TSTypeQuery,
    AstType::TSImportType,
    AstType::TSImportTypeQualifiedName,
    AstType::TSFunctionType,
    AstType::TSConstructorType,
    AstType::TSMappedType,
    AstType::TSTemplateLiteralType,
    AstType::TSAsExpression,
    AstType::TSSatisfiesExpression,
    AstType::TSTypeAssertion,
    AstType::TSImportEqualsDeclaration,
    AstType::TSExternalModuleReference,
    AstType::TSNonNullExpression,
    AstType::Decorator,
    AstType::TSExportAssignment,
    AstType::TSNamespaceExportDeclaration,
    AstType::TSInstantiationExpression,
    AstType::JSDocNullableType,
    AstType::JSDocNonNullableType,
    AstType::JSDocUnknownType,
];

// A kind added after the last one must join the list too.
const _: () = assert!(EVERY_KIND.len() == AstType::JSDocUnknownType as usize + 1);

#[test]
fn typescript_kinds_start_at_the_first_typescript_kind() {
    for ty in EVERY_KIND {
        assert_eq!(
            ty as u8 >= FIRST_TYPESCRIPT_KIND,
            is_typescript(ty),
            "{ty:?}"
        );
    }
}
